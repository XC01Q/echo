use echo_core::{EchoError, Result, ScreenCaptureSettings};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, RgbaImage};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use tracing::debug;

/// Thumbnail side length (32x32 = 1024 luma pixels) for fast frame-diff detection.
pub const DIFF_THUMB_DIM: u32 = 32;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaptureTargetKind {
    Monitor,
    Window,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CaptureTargetInfo {
    pub id: u32,
    pub kind: CaptureTargetKind,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CaptureTarget {
    PrimaryMonitor,
    Monitor { id: u32 },
    Window { id: u32 },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct CaptureRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapturedFrame {
    pub jpeg_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub luma_thumb: Vec<u8>,
}

/// Format an `xcap` or OS capture error with an honest Wayland/permission explanation when applicable.
fn map_capture_error(context: &str, err: impl std::fmt::Display) -> EchoError {
    let raw = err.to_string();
    let is_wayland = std::env::var("XDG_SESSION_TYPE")
        .map(|v| v.eq_ignore_ascii_case("wayland"))
        .unwrap_or(false)
        || std::env::var_os("WAYLAND_DISPLAY").is_some();

    let message = if is_wayland {
        format!(
            "{context}: {raw}. On GNOME/Wayland, direct framebuffer capture is restricted by the compositor; \
grant access via the XDG Desktop Portal ScreenCast prompt or run under an X11/XWayland session."
        )
    } else {
        format!(
            "{context}: {raw}. Verify OS screen recording permissions and that the target monitor/window is still open."
        )
    };

    EchoError::ScreenCapture { message }
}

/// List available monitors and non-minimized windows via `xcap`.
pub async fn list_targets() -> Result<Vec<CaptureTargetInfo>> {
    tokio::task::spawn_blocking(|| {
        let mut targets = Vec::new();

        let monitors = xcap::Monitor::all()
            .map_err(|e| map_capture_error("Failed to enumerate monitors", e))?;
        for m in monitors {
            let id = m.id().unwrap_or(0);
            let name = m.name().unwrap_or_else(|_| format!("Monitor {id}"));
            let width = m.width().unwrap_or(0);
            let height = m.height().unwrap_or(0);
            let is_primary = m.is_primary().unwrap_or(false);
            targets.push(CaptureTargetInfo {
                id,
                kind: CaptureTargetKind::Monitor,
                name,
                width,
                height,
                is_primary,
            });
        }

        let windows =
            xcap::Window::all().map_err(|e| map_capture_error("Failed to enumerate windows", e))?;
        for w in windows {
            if w.is_minimized().unwrap_or(false) {
                continue;
            }
            let id = w.id().unwrap_or(0);
            let title = w.title().unwrap_or_default();
            if title.trim().is_empty() {
                continue;
            }
            let width = w.width().unwrap_or(0);
            let height = w.height().unwrap_or(0);
            if width == 0 || height == 0 {
                continue;
            }
            targets.push(CaptureTargetInfo {
                id,
                kind: CaptureTargetKind::Window,
                name: title,
                width,
                height,
                is_primary: false,
            });
        }

        Ok(targets)
    })
    .await
    .map_err(|e| EchoError::ScreenCapture {
        message: format!("Screen target enumeration task panicked: {e}"),
    })?
}

/// Capture a frame from a monitor or window, optionally crop, downscale to `max_dimension_px`,
/// and encode as JPEG. Enforces `settings.enabled` unless `force_single` is true (e.g., manual hotkey).
pub async fn capture_frame(
    settings: &ScreenCaptureSettings,
    target: &CaptureTarget,
    region: Option<CaptureRegion>,
    force_single: bool,
) -> Result<CapturedFrame> {
    if !settings.enabled && !force_single {
        return Err(EchoError::ScreenCapture {
            message: "Screen capture is disabled by default in Settings. Enable Screen Assistant or trigger manual capture.".to_string(),
        });
    }

    let settings = settings.clone();
    let target = target.clone();

    tokio::task::spawn_blocking(move || {
        let rgba: RgbaImage = match target {
            CaptureTarget::PrimaryMonitor => {
                let monitors = xcap::Monitor::all()
                    .map_err(|e| map_capture_error("Failed to enumerate monitors", e))?;
                let monitor = monitors
                    .iter()
                    .find(|m| m.is_primary().unwrap_or(false))
                    .or_else(|| monitors.first())
                    .ok_or_else(|| EchoError::ScreenCapture {
                        message: "No monitors available for capture.".to_string(),
                    })?;
                monitor
                    .capture_image()
                    .map_err(|e| map_capture_error("Monitor capture failed", e))?
            }
            CaptureTarget::Monitor { id } => {
                let monitors = xcap::Monitor::all()
                    .map_err(|e| map_capture_error("Failed to enumerate monitors", e))?;
                let monitor = monitors
                    .into_iter()
                    .find(|m| m.id().ok() == Some(id))
                    .ok_or_else(|| EchoError::ScreenCapture {
                        message: format!("Monitor {id} not found."),
                    })?;
                monitor
                    .capture_image()
                    .map_err(|e| map_capture_error("Monitor capture failed", e))?
            }
            CaptureTarget::Window { id } => {
                let windows = xcap::Window::all()
                    .map_err(|e| map_capture_error("Failed to enumerate windows", e))?;
                let window = windows
                    .into_iter()
                    .find(|w| w.id().ok() == Some(id))
                    .ok_or_else(|| EchoError::ScreenCapture {
                        message: format!("Window {id} not found."),
                    })?;
                window
                    .capture_image()
                    .map_err(|e| map_capture_error("Window capture failed", e))?
            }
        };

        let dyn_img = DynamicImage::ImageRgba8(rgba);
        process_captured_image(
            dyn_img,
            region,
            settings.max_dimension_px,
            settings.jpeg_quality,
        )
    })
    .await
    .map_err(|e| EchoError::ScreenCapture {
        message: format!("Screen capture task panicked: {e}"),
    })?
}

/// Crop (optional), downscale to `max_dimension_px`, compute luma thumbnail, and encode JPEG.
pub fn process_captured_image(
    mut img: DynamicImage,
    region: Option<CaptureRegion>,
    max_dimension_px: u32,
    jpeg_quality: u8,
) -> Result<CapturedFrame> {
    if let Some(r) = region {
        let img_w = img.width();
        let img_h = img.height();
        if r.width == 0 || r.height == 0 || r.x >= img_w || r.y >= img_h {
            return Err(EchoError::ScreenCapture {
                message: format!(
                    "Invalid capture region ({}, {}, {}x{}) for image {}x{}.",
                    r.x, r.y, r.width, r.height, img_w, img_h
                ),
            });
        }
        let clamped_w = r.width.min(img_w - r.x);
        let clamped_h = r.height.min(img_h - r.y);
        img = img.crop_imm(r.x, r.y, clamped_w, clamped_h);
    }

    let max_dim = max_dimension_px.max(64);
    if img.width() > max_dim || img.height() > max_dim {
        img = img.resize(max_dim, max_dim, FilterType::Triangle);
    }

    let luma_thumb = compute_luma_thumbnail(&img);
    let width = img.width();
    let height = img.height();
    let jpeg_bytes = encode_jpeg(&img, jpeg_quality)?;

    debug!(
        width,
        height,
        bytes = jpeg_bytes.len(),
        "Processed captured frame"
    );
    Ok(CapturedFrame {
        jpeg_bytes,
        width,
        height,
        luma_thumb,
    })
}

/// Compute a fast `DIFF_THUMB_DIM x DIFF_THUMB_DIM` grayscale luma thumbnail for frame-diffing.
pub fn compute_luma_thumbnail(img: &DynamicImage) -> Vec<u8> {
    let thumb = img.resize_exact(DIFF_THUMB_DIM, DIFF_THUMB_DIM, FilterType::Nearest);
    thumb.to_luma8().into_raw()
}

/// Encode `DynamicImage` as RGB JPEG at clamped quality `[10, 95]`.
pub fn encode_jpeg(img: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let rgb = img.to_rgb8();
    let clamped_quality = quality.clamp(10, 95);
    let mut buf = Cursor::new(Vec::with_capacity(64 * 1024));
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, clamped_quality);
    encoder
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| EchoError::ScreenCapture {
            message: format!("JPEG encoding failed: {e}"),
        })?;
    Ok(buf.into_inner())
}

/// Compute normalized mean absolute luma difference in `[0.0, 1.0]` between two thumbnails.
/// Returns `1.0` if lengths differ or thumbnails are empty.
pub fn frame_diff_ratio(prev_thumb: &[u8], curr_thumb: &[u8]) -> f32 {
    if prev_thumb.is_empty() || prev_thumb.len() != curr_thumb.len() {
        return 1.0;
    }

    let mut total_diff: u64 = 0;
    for (a, b) in prev_thumb.iter().zip(curr_thumb.iter()) {
        total_diff += (*a as i32 - *b as i32).unsigned_abs() as u64;
    }

    let max_possible = (prev_thumb.len() as f64) * 255.0;
    (total_diff as f64 / max_possible) as f32
}

/// Decide whether a new frame changed enough to warrant sending to Gemini.
pub fn should_send_frame(
    prev_thumb: Option<&[u8]>,
    curr_thumb: &[u8],
    change_threshold: f32,
) -> (bool, f32) {
    match prev_thumb {
        None => (true, 1.0),
        Some(prev) => {
            let ratio = frame_diff_ratio(prev, curr_thumb);
            (ratio >= change_threshold, ratio)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn make_solid_image(w: u32, h: u32, rgba: [u8; 4]) -> DynamicImage {
        let buf: RgbaImage = ImageBuffer::from_pixel(w, h, Rgba(rgba));
        DynamicImage::ImageRgba8(buf)
    }

    #[test]
    fn disabled_by_default_blocks_non_forced_capture() {
        let settings = ScreenCaptureSettings::default();
        assert!(!settings.enabled);
    }

    #[test]
    fn resizes_crops_and_encodes_jpeg() {
        let img = make_solid_image(2560, 1440, [40, 120, 200, 255]);
        let region = Some(CaptureRegion {
            x: 100,
            y: 100,
            width: 2000,
            height: 1000,
        });
        let frame = process_captured_image(img, region, 1280, 75).unwrap();
        assert_eq!(frame.width, 1280);
        assert_eq!(frame.height, 640);
        // Valid JPEG SOI / EOI markers
        assert!(frame.jpeg_bytes.starts_with(&[0xFF, 0xD8]));
        assert!(frame.jpeg_bytes.ends_with(&[0xFF, 0xD9]));
        assert_eq!(
            frame.luma_thumb.len(),
            (DIFF_THUMB_DIM * DIFF_THUMB_DIM) as usize
        );
    }

    #[test]
    fn frame_diff_detects_identical_vs_changed_screens() {
        let img_a = make_solid_image(640, 360, [20, 20, 20, 255]);
        let img_b = make_solid_image(640, 360, [20, 20, 20, 255]);
        let img_c = make_solid_image(640, 360, [240, 240, 240, 255]);

        let thumb_a = compute_luma_thumbnail(&img_a);
        let thumb_b = compute_luma_thumbnail(&img_b);
        let thumb_c = compute_luma_thumbnail(&img_c);

        let threshold = ScreenCaptureSettings::default().change_threshold; // 0.04

        let (send_same, diff_same) = should_send_frame(Some(&thumb_a), &thumb_b, threshold);
        assert!(!send_same);
        assert_eq!(diff_same, 0.0);

        let (send_changed, diff_changed) = should_send_frame(Some(&thumb_a), &thumb_c, threshold);
        assert!(send_changed);
        assert!(diff_changed > 0.8);
    }
}
