//! Windows-specific WASAPI capture and process enumeration implementation.

use std::collections::HashSet;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use audio_engine::{
    AudioPipeline, CombinedMixer, MixerConfig, StreamingResampler, downmix_to_mono_f32,
    i16_slice_to_f32, i24_msb_in_i32_to_i16,
};
use echo_core::{
    AudioCaptureConfig, AudioDeviceInfo, AudioDeviceKind, AudioFrame, AudioMode, AudioProcessInfo,
    EchoError, GEMINI_INPUT_SAMPLE_RATE, Result,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use wasapi::{
    AudioClient, Device, DeviceCollection, DeviceEnumerator, Direction, SampleType, StreamMode,
    WaveFormat,
};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

use crate::detect::{is_bluetooth_hfp, is_usb_audio_interface};

const WAIT_TIMEOUT_MS: u32 = 20;
const MAX_RECONNECT_ATTEMPTS: usize = 3;

fn audio_err(code: &str, message: impl Into<String>, recoverable: bool) -> EchoError {
    EchoError::AudioDevice {
        code: code.to_string(),
        message: message.into(),
        recoverable,
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn list_devices_sync() -> Result<Vec<AudioDeviceInfo>> {
    let _ = wasapi::initialize_mta();
    let enumerator = DeviceEnumerator::new().map_err(|e| {
        audio_err(
            "WASAPI_ENUM_INIT",
            format!("DeviceEnumerator failed: {e}"),
            true,
        )
    })?;

    let default_render_id = enumerator
        .get_default_device(Direction::Render)
        .ok()
        .and_then(|d| d.get_id().ok());
    let default_capture_id = enumerator
        .get_default_device(Direction::Capture)
        .ok()
        .and_then(|d| d.get_id().ok());

    let mut devices = Vec::new();

    if let Ok(collection) = enumerator.get_device_collection(Direction::Render) {
        collect_devices(
            &collection,
            AudioDeviceKind::RenderLoopback,
            default_render_id.as_deref(),
            &mut devices,
        );
    }

    if let Ok(collection) = enumerator.get_device_collection(Direction::Capture) {
        collect_devices(
            &collection,
            AudioDeviceKind::Microphone,
            default_capture_id.as_deref(),
            &mut devices,
        );
    }

    Ok(devices)
}

fn collect_devices(
    collection: &DeviceCollection,
    kind: AudioDeviceKind,
    default_id: Option<&str>,
    out: &mut Vec<AudioDeviceInfo>,
) {
    let count = collection.get_nbr_devices().unwrap_or(0);
    for idx in 0..count {
        let Ok(dev) = collection.get_device_at_index(idx) else {
            continue;
        };
        let Ok(id) = dev.get_id() else {
            continue;
        };
        let name = dev
            .get_friendlyname()
            .unwrap_or_else(|_| format!("Audio Device {idx}"));
        let (sample_rate, channels) = dev
            .get_iaudioclient()
            .and_then(|c| c.get_mixformat())
            .map(|wf| (wf.get_samplespersec(), wf.get_nchannels()))
            .unwrap_or((48_000, 2));

        let is_default = default_id.is_some_and(|def| def == id);
        let hfp = is_bluetooth_hfp(&name);
        let usb = is_usb_audio_interface(&name);

        out.push(AudioDeviceInfo {
            id,
            name,
            kind,
            is_default,
            is_bluetooth_hfp: hfp,
            is_usb_interface: usb,
            sample_rate,
            channels,
        });
    }
}

pub fn list_processes_sync() -> Result<Vec<AudioProcessInfo>> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(|e| {
        audio_err(
            "WIN32_PROCESS_ENUM",
            format!("CreateToolhelp32Snapshot failed: {e}"),
            true,
        )
    })?;

    let mut processes = Vec::new();
    let mut seen = HashSet::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid > 4 {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                    if !name.is_empty() && seen.insert((pid, name.clone())) {
                        processes.push(AudioProcessInfo { pid, name });
                    }
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }

    processes.sort_by_key(|a| a.name.to_lowercase());
    Ok(processes)
}

#[derive(Debug, Clone)]
enum CaptureTarget {
    SystemLoopback { device_id: Option<String> },
    Microphone { device_id: Option<String> },
    ApplicationProcess { pid: u32 },
}

pub async fn start_capture_async(
    config: AudioCaptureConfig,
    frame_tx: mpsc::Sender<AudioFrame>,
    cancel: CancellationToken,
) -> Result<()> {
    match config.mode {
        AudioMode::SystemAudio => {
            let target = CaptureTarget::SystemLoopback {
                device_id: config.system_device_id.clone(),
            };
            let chunk_ms = config.chunk_ms;
            tokio::task::spawn_blocking(move || {
                capture_single_loop(target, chunk_ms, frame_tx, cancel)
            })
            .await
            .map_err(|e| EchoError::Internal {
                message: format!("System audio capture thread panicked: {e}"),
            })?
        }
        AudioMode::Microphone => {
            let target = CaptureTarget::Microphone {
                device_id: config.mic_device_id.clone(),
            };
            let chunk_ms = config.chunk_ms;
            tokio::task::spawn_blocking(move || {
                capture_single_loop(target, chunk_ms, frame_tx, cancel)
            })
            .await
            .map_err(|e| EchoError::Internal {
                message: format!("Microphone capture thread panicked: {e}"),
            })?
        }
        AudioMode::ApplicationProcess { pid, .. } => {
            let target = CaptureTarget::ApplicationProcess { pid };
            let chunk_ms = config.chunk_ms;
            tokio::task::spawn_blocking(move || {
                capture_single_loop(target, chunk_ms, frame_tx, cancel)
            })
            .await
            .map_err(|e| EchoError::Internal {
                message: format!("Process loopback capture thread panicked: {e}"),
            })?
        }
        AudioMode::Combined => run_combined_capture(config, frame_tx, cancel).await,
    }
}

async fn run_combined_capture(
    config: AudioCaptureConfig,
    frame_tx: mpsc::Sender<AudioFrame>,
    cancel: CancellationToken,
) -> Result<()> {
    let (sys_tx, mut sys_rx) = mpsc::channel::<Vec<i16>>(32);
    let (mic_tx, mut mic_rx) = mpsc::channel::<Vec<i16>>(32);

    let sys_target = CaptureTarget::SystemLoopback {
        device_id: config.system_device_id.clone(),
    };
    let mic_target = CaptureTarget::Microphone {
        device_id: config.mic_device_id.clone(),
    };

    let child_cancel = cancel.child_token();
    let sys_cancel = child_cancel.clone();
    let mic_cancel = child_cancel.clone();

    let sys_handle =
        tokio::task::spawn_blocking(move || capture_pcm_loop(sys_target, sys_tx, sys_cancel));
    let mic_handle =
        tokio::task::spawn_blocking(move || capture_pcm_loop(mic_target, mic_tx, mic_cancel));

    let mut mixer = CombinedMixer::new(MixerConfig::default());
    let mut pipeline = AudioPipeline::new(config.chunk_ms);
    let mut mixed_buf = Vec::with_capacity(1024);
    let mut interval = tokio::time::interval(Duration::from_millis(20));
    let mut sys_closed = false;
    let mut mic_closed = false;

    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            res = sys_rx.recv(), if !sys_closed => {
                match res {
                    Some(samples) => mixer.push_system(&samples),
                    None => {
                        sys_closed = true;
                        if mic_closed {
                            break;
                        }
                    }
                }
            }
            res = mic_rx.recv(), if !mic_closed => {
                match res {
                    Some(samples) => mixer.push_mic(&samples),
                    None => {
                        mic_closed = true;
                        if sys_closed {
                            break;
                        }
                    }
                }
            }
            _ = interval.tick() => {
                mixer.drain_mixed(pipeline.chunk_samples(), &mut mixed_buf);
                if !mixed_buf.is_empty()
                    && !pipeline.push_and_send(&mixed_buf, now_epoch_ms(), &frame_tx)
                {
                    break;
                }
            }
        }
    }

    child_cancel.cancel();
    drop(sys_rx);
    drop(mic_rx);

    let sys_res = sys_handle.await.map_err(|e| EchoError::Internal {
        message: format!("System loopback capture thread panicked: {e}"),
    })?;
    let mic_res = mic_handle.await.map_err(|e| EchoError::Internal {
        message: format!("Microphone capture thread panicked: {e}"),
    })?;

    sys_res?;
    mic_res?;
    Ok(())
}

fn find_device(
    enumerator: &DeviceEnumerator,
    direction: Direction,
    device_id: Option<&str>,
) -> Result<Device> {
    if let Some(id) = device_id {
        if let Ok(collection) = enumerator.get_device_collection(direction) {
            let count = collection.get_nbr_devices().unwrap_or(0);
            for idx in 0..count {
                if let Ok(dev) = collection.get_device_at_index(idx)
                    && dev.get_id().ok().as_deref() == Some(id)
                {
                    return Ok(dev);
                }
            }
        }
        return Err(audio_err(
            "AUDIO_DEVICE_NOT_FOUND",
            format!("Requested audio device '{id}' not found"),
            true,
        ));
    }
    enumerator.get_default_device(direction).map_err(|e| {
        audio_err(
            "AUDIO_DEFAULT_DEVICE_MISSING",
            format!("No default {direction:?} device available: {e}"),
            true,
        )
    })
}

fn open_wasapi_client(target: &CaptureTarget) -> Result<(AudioClient, WaveFormat)> {
    let _ = wasapi::initialize_mta();
    let (mut client, wavefmt) = match target {
        CaptureTarget::SystemLoopback { device_id } => {
            let enumerator = DeviceEnumerator::new().map_err(|e| {
                audio_err(
                    "WASAPI_ENUM_INIT",
                    format!("DeviceEnumerator failed: {e}"),
                    true,
                )
            })?;
            let dev = find_device(&enumerator, Direction::Render, device_id.as_deref())?;
            let client = dev.get_iaudioclient().map_err(|e| {
                audio_err(
                    "WASAPI_CLIENT_INIT",
                    format!("get_iaudioclient failed: {e}"),
                    true,
                )
            })?;
            let fmt = client.get_mixformat().map_err(|e| {
                audio_err(
                    "WASAPI_MIXFORMAT",
                    format!("get_mixformat failed: {e}"),
                    true,
                )
            })?;
            (client, fmt)
        }
        CaptureTarget::Microphone { device_id } => {
            let enumerator = DeviceEnumerator::new().map_err(|e| {
                audio_err(
                    "WASAPI_ENUM_INIT",
                    format!("DeviceEnumerator failed: {e}"),
                    true,
                )
            })?;
            let dev = find_device(&enumerator, Direction::Capture, device_id.as_deref())?;
            let client = dev.get_iaudioclient().map_err(|e| {
                audio_err(
                    "WASAPI_CLIENT_INIT",
                    format!("get_iaudioclient failed: {e}"),
                    true,
                )
            })?;
            let fmt = client.get_mixformat().map_err(|e| {
                audio_err(
                    "WASAPI_MIXFORMAT",
                    format!("get_mixformat failed: {e}"),
                    true,
                )
            })?;
            (client, fmt)
        }
        CaptureTarget::ApplicationProcess { pid } => {
            let client = AudioClient::new_application_loopback_client(*pid, true).map_err(|e| {
                audio_err(
                    "WASAPI_PROCESS_LOOPBACK",
                    format!("Process loopback for PID {pid} failed: {e}"),
                    true,
                )
            })?;
            let fmt = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
            (client, fmt)
        }
    };

    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: 200_000, // 20 ms
    };
    client
        .initialize_client(&wavefmt, Direction::Capture, mode, None)
        .map_err(|e| {
            audio_err(
                "WASAPI_INITIALIZE_CLIENT",
                format!("initialize_client failed: {e}"),
                true,
            )
        })?;

    Ok((client, wavefmt))
}

fn capture_single_loop(
    target: CaptureTarget,
    chunk_ms: u32,
    frame_tx: mpsc::Sender<AudioFrame>,
    cancel: CancellationToken,
) -> Result<()> {
    let mut pipeline = AudioPipeline::new(chunk_ms);
    run_wasapi_with_reconnect(target, cancel, |pcm_i16| {
        pipeline.push_and_send(pcm_i16, now_epoch_ms(), &frame_tx)
    })
}

fn capture_pcm_loop(
    target: CaptureTarget,
    pcm_tx: mpsc::Sender<Vec<i16>>,
    cancel: CancellationToken,
) -> Result<()> {
    run_wasapi_with_reconnect(target, cancel, |pcm_i16| {
        if pcm_i16.is_empty() {
            return true;
        }
        match pcm_tx.try_send(pcm_i16.to_vec()) {
            Ok(()) | Err(mpsc::error::TrySendError::Full(_)) => true,
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        }
    })
}

fn run_wasapi_with_reconnect<F>(
    target: CaptureTarget,
    cancel: CancellationToken,
    mut on_samples: F,
) -> Result<()>
where
    F: FnMut(&[i16]) -> bool,
{
    let mut attempts = 0usize;
    while !cancel.is_cancelled() {
        match run_wasapi_session(&target, &cancel, &mut on_samples) {
            Ok(()) => return Ok(()),
            Err(err) => {
                attempts += 1;
                if attempts > MAX_RECONNECT_ATTEMPTS || cancel.is_cancelled() {
                    return Err(err);
                }
                warn!("WASAPI capture error (attempt {attempts}/{MAX_RECONNECT_ATTEMPTS}): {err}");
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
    Ok(())
}

fn run_wasapi_session<F>(
    target: &CaptureTarget,
    cancel: &CancellationToken,
    on_samples: &mut F,
) -> Result<()>
where
    F: FnMut(&[i16]) -> bool,
{
    let (client, wavefmt) = open_wasapi_client(target)?;
    let h_event = client.set_get_eventhandle().map_err(|e| {
        audio_err(
            "WASAPI_EVENT_HANDLE",
            format!("set_get_eventhandle failed: {e}"),
            true,
        )
    })?;
    let capture_client = client.get_audiocaptureclient().map_err(|e| {
        audio_err(
            "WASAPI_CAPTURE_CLIENT",
            format!("get_audiocaptureclient failed: {e}"),
            true,
        )
    })?;

    let src_rate = wavefmt.get_samplespersec();
    let channels = wavefmt.get_nchannels();
    let bits = wavefmt.get_bitspersample();
    let valid_bits = wavefmt.get_validbitspersample();
    let sample_type = wavefmt.get_subformat().unwrap_or(SampleType::Float);
    let block_align = wavefmt.get_blockalign() as usize;

    info!(
        "Started WASAPI capture: rate={src_rate}, ch={channels}, bits={bits}/{valid_bits}, type={sample_type:?}"
    );

    client.start_stream().map_err(|e| {
        audio_err(
            "WASAPI_START_STREAM",
            format!("start_stream failed: {e}"),
            true,
        )
    })?;

    let mut resampler = StreamingResampler::new_to_gemini(src_rate);
    let mut raw_bytes: Vec<u8> = Vec::with_capacity(8192);
    let mut interleaved_f32: Vec<f32> = Vec::with_capacity(2048);
    let mut mono_f32: Vec<f32> = Vec::with_capacity(1024);
    let mut resampled_i16: Vec<i16> = Vec::with_capacity(1024);
    let silence_20ms =
        vec![0i16; (GEMINI_INPUT_SAMPLE_RATE as usize * WAIT_TIMEOUT_MS as usize) / 1000];
    let mut last_emit = Instant::now();

    while !cancel.is_cancelled() {
        let signaled = h_event.wait_for_event(WAIT_TIMEOUT_MS);
        if signaled.is_err() {
            // Timeout on silent endpoint: emit 20ms of silence so downstream never stalls.
            if last_emit.elapsed() >= Duration::from_millis(WAIT_TIMEOUT_MS as u64) {
                last_emit = Instant::now();
                if !on_samples(&silence_20ms) {
                    break;
                }
            }
            continue;
        }

        loop {
            let next_frames = match capture_client.get_next_packet_size() {
                Ok(Some(n)) if n > 0 => n,
                Ok(_) => break,
                Err(e) => {
                    let _ = client.stop_stream();
                    return Err(audio_err(
                        "AUDIO_DEVICE_INVALIDATED",
                        format!("WASAPI get_next_packet_size failed: {e}"),
                        true,
                    ));
                }
            };

            raw_bytes.resize(next_frames as usize * block_align.max(1), 0);
            let (frames_read, buf_info) = match capture_client.read_from_device(&mut raw_bytes) {
                Ok(res) => res,
                Err(e) => {
                    let _ = client.stop_stream();
                    return Err(audio_err(
                        "AUDIO_DEVICE_INVALIDATED",
                        format!("WASAPI read_from_device failed: {e}"),
                        true,
                    ));
                }
            };

            if buf_info.flags.silent {
                let silent_frames = if frames_read > 0 {
                    frames_read
                } else {
                    next_frames
                };
                let target_samples = ((silent_frames as u64 * GEMINI_INPUT_SAMPLE_RATE as u64)
                    / src_rate.max(1) as u64) as usize;
                if target_samples > 0 {
                    resampled_i16.clear();
                    resampled_i16.resize(target_samples, 0);
                    if !on_samples(&resampled_i16) {
                        let _ = client.stop_stream();
                        return Ok(());
                    }
                }
                last_emit = Instant::now();
                continue;
            }

            let valid_bytes = (frames_read as usize * block_align).min(raw_bytes.len());
            if valid_bytes == 0 {
                continue;
            }

            decode_to_interleaved_f32(
                &raw_bytes[..valid_bytes],
                sample_type,
                bits,
                &mut interleaved_f32,
            );
            downmix_to_mono_f32(&interleaved_f32, channels, &mut mono_f32);
            resampler.process_f32_to_i16(&mono_f32, &mut resampled_i16);

            if !resampled_i16.is_empty() {
                last_emit = Instant::now();
                if !on_samples(&resampled_i16) {
                    let _ = client.stop_stream();
                    return Ok(());
                }
            }
        }
    }

    debug!("Stopping WASAPI capture stream");
    let _ = client.stop_stream();
    Ok(())
}

fn decode_to_interleaved_f32(raw: &[u8], sample_type: SampleType, bits: u16, out: &mut Vec<f32>) {
    out.clear();
    match (sample_type, bits) {
        (SampleType::Float, 32) => {
            out.reserve(raw.len() / 4);
            for &chunk in raw.as_chunks::<4>().0 {
                let s = f32::from_le_bytes(chunk);
                out.push(if s.is_finite() {
                    s.clamp(-1.0, 1.0)
                } else {
                    0.0
                });
            }
        }
        (SampleType::Int, 16) => {
            let mut tmp_i16 = Vec::with_capacity(raw.len() / 2);
            for &chunk in raw.as_chunks::<2>().0 {
                tmp_i16.push(i16::from_le_bytes(chunk));
            }
            i16_slice_to_f32(&tmp_i16, out);
        }
        (SampleType::Int, 32) => {
            out.reserve(raw.len() / 4);
            for &chunk in raw.as_chunks::<4>().0 {
                let s32 = i32::from_le_bytes(chunk);
                let s16 = i24_msb_in_i32_to_i16(s32);
                out.push(s16 as f32 / 32768.0);
            }
        }
        _ => {
            // Unsupported/exotic bit depth: emit silence of safe length
            out.resize(raw.len() / 2, 0.0);
        }
    }
}
