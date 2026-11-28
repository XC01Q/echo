//! Windows WASAPI audio capture backend implementing [`echo_core::AudioCaptureBackend`].
//!
//! Supports:
//! - System loopback (`Direction::Render` opened in loopback mode)
//! - Microphone capture (`Direction::Capture`)
//! - Combined mode (System loopback + Microphone mixed via `audio_engine::CombinedMixer`)
//! - Per-application process loopback (`AudioClient::new_application_loopback_client(pid, true)`)
//! - Finite event wait timeouts (`wait_for_event(20)`) emitting silence on idle endpoints
//! - Clean `#[cfg(not(target_os = "windows"))]` stub for cross-platform workspace checks.

pub mod detect;

use async_trait::async_trait;
use echo_core::{
    AudioCaptureBackend, AudioCaptureConfig, AudioDeviceInfo, AudioFrame, AudioProcessInfo,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[cfg(target_os = "windows")]
mod imp;

/// Windows WASAPI implementation of [`AudioCaptureBackend`].
#[derive(Debug, Default, Clone)]
pub struct WindowsAudioBackend;

impl WindowsAudioBackend {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl AudioCaptureBackend for WindowsAudioBackend {
    async fn list_devices(&self) -> echo_core::Result<Vec<AudioDeviceInfo>> {
        #[cfg(target_os = "windows")]
        {
            tokio::task::spawn_blocking(imp::list_devices_sync)
                .await
                .map_err(|e| echo_core::EchoError::Internal {
                    message: format!("Audio device enumeration task panicked: {e}"),
                })?
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(Vec::new())
        }
    }

    async fn list_processes(&self) -> echo_core::Result<Vec<AudioProcessInfo>> {
        #[cfg(target_os = "windows")]
        {
            tokio::task::spawn_blocking(imp::list_processes_sync)
                .await
                .map_err(|e| echo_core::EchoError::Internal {
                    message: format!("Process enumeration task panicked: {e}"),
                })?
        }
        #[cfg(not(target_os = "windows"))]
        {
            Ok(Vec::new())
        }
    }

    async fn start_capture(
        &self,
        config: AudioCaptureConfig,
        frame_tx: mpsc::Sender<AudioFrame>,
        cancel: CancellationToken,
    ) -> echo_core::Result<()> {
        #[cfg(target_os = "windows")]
        {
            imp::start_capture_async(config, frame_tx, cancel).await
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (config, frame_tx, cancel);
            Err(echo_core::EchoError::Configuration {
                message: "WindowsAudioBackend is only supported on Windows".to_string(),
            })
        }
    }
}

#[cfg(all(test, target_os = "windows"))]
mod hardware_tests {
    use std::time::{Duration, Instant};

    use echo_core::{
        AudioCaptureBackend, AudioCaptureConfig, AudioDeviceKind, AudioMode, GEMINI_INPUT_CHANNELS,
        GEMINI_INPUT_SAMPLE_RATE,
    };
    use tokio::sync::mpsc;
    use tokio_util::sync::CancellationToken;

    use crate::WindowsAudioBackend;

    async fn run_timed_capture(
        backend: &WindowsAudioBackend,
        mode: AudioMode,
        duration: Duration,
    ) -> (usize, Duration, f32, f32) {
        let (tx, mut rx) = mpsc::channel(64);
        let cancel = CancellationToken::new();
        let cap_cancel = cancel.clone();
        let b = backend.clone();
        let config = AudioCaptureConfig {
            mode,
            system_device_id: None,
            mic_device_id: None,
            chunk_ms: 40,
        };

        let task = tokio::spawn(async move { b.start_capture(config, tx, cap_cancel).await });
        let start = Instant::now();
        let mut frames = 0usize;
        let mut max_rms = 0.0_f32;
        let mut max_peak = 0.0_f32;

        let deadline = tokio::time::sleep(duration);
        tokio::pin!(deadline);

        loop {
            tokio::select! {
                _ = &mut deadline => break,
                maybe_frame = rx.recv() => {
                    match maybe_frame {
                        Some(frame) => {
                            assert_eq!(frame.sample_rate, GEMINI_INPUT_SAMPLE_RATE);
                            assert_eq!(frame.channels, GEMINI_INPUT_CHANNELS);
                            assert_eq!(frame.pcm_i16.len(), 640);
                            frames += 1;
                            max_rms = max_rms.max(frame.rms);
                            max_peak = max_peak.max(frame.peak);
                        }
                        None => break,
                    }
                }
            }
        }

        let elapsed = start.elapsed();
        cancel.cancel();
        let res = tokio::time::timeout(Duration::from_secs(3), task)
            .await
            .expect("capture task did not exit within 3s after cancel")
            .expect("capture task panicked");
        res.expect("capture task returned error");

        (frames, elapsed, max_rms, max_peak)
    }

    #[tokio::test]
    #[ignore = "Requires Windows WASAPI audio hardware"]
    async fn real_windows_wasapi_hardware_validation() {
        let backend = WindowsAudioBackend::new();

        let devices = backend.list_devices().await.expect("list_devices failed");
        println!("WASAPI devices found: {}", devices.len());
        for d in &devices {
            println!(
                "  [{:?}] {} | {} Hz {}ch | default={} usb={} bt_hfp={}",
                d.kind,
                d.name,
                d.sample_rate,
                d.channels,
                d.is_default,
                d.is_usb_interface,
                d.is_bluetooth_hfp
            );
        }
        assert!(
            !devices.is_empty(),
            "Expected at least one WASAPI audio device on Windows host"
        );

        let processes = backend
            .list_processes()
            .await
            .expect("list_processes failed");
        println!("Desktop processes found: {}", processes.len());
        assert!(
            !processes.is_empty(),
            "Expected at least one running process"
        );

        let (sys_frames, sys_elapsed, sys_rms, sys_peak) = run_timed_capture(
            &backend,
            AudioMode::SystemAudio,
            Duration::from_millis(2500),
        )
        .await;
        let avg_ms = if sys_frames > 0 {
            sys_elapsed.as_secs_f64() * 1000.0 / (sys_frames as f64)
        } else {
            0.0
        };
        println!(
            "SystemAudio: frames={sys_frames}, elapsed={sys_elapsed:?}, avg_interval_ms={avg_ms:.2}, max_rms={sys_rms:.4}, max_peak={sys_peak:.4}"
        );
        assert!(
            sys_frames >= 20,
            "Expected >= 20 frames in 2.5s (even on silent endpoint), got {sys_frames}"
        );

        let has_mic = devices
            .iter()
            .any(|d| d.kind == AudioDeviceKind::Microphone);
        if has_mic {
            let (mic_frames, mic_elapsed, mic_rms, mic_peak) =
                run_timed_capture(&backend, AudioMode::Microphone, Duration::from_millis(1200))
                    .await;
            println!(
                "Microphone: frames={mic_frames}, elapsed={mic_elapsed:?}, max_rms={mic_rms:.4}, max_peak={mic_peak:.4}"
            );
            assert!(
                mic_frames >= 5,
                "Expected >= 5 Microphone frames in 1.2s, got {mic_frames}"
            );

            let (comb_frames, comb_elapsed, comb_rms, comb_peak) =
                run_timed_capture(&backend, AudioMode::Combined, Duration::from_millis(1200)).await;
            println!(
                "Combined: frames={comb_frames}, elapsed={comb_elapsed:?}, max_rms={comb_rms:.4}, max_peak={comb_peak:.4}"
            );
            assert!(
                comb_frames >= 5,
                "Expected >= 5 Combined frames in 1.2s, got {comb_frames}"
            );
        } else {
            println!("No Microphone endpoint found; skipping Microphone and Combined capture.");
        }
    }
}
