//! Linux-specific `pactl` / `wpctl` / `pw-cli` / `parec` / `pw-record` capture implementation.

use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use audio_engine::{AudioPipeline, CombinedMixer, MixerConfig};
use echo_core::{
    AudioCaptureConfig, AudioDeviceInfo, AudioFrame, AudioMode, AudioProcessInfo, EchoError,
    GEMINI_INPUT_SAMPLE_RATE, Result,
};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

use crate::parser::{
    decode_s16le_with_carry, parse_pactl_sink_inputs, parse_pactl_sources, parse_pw_cli_nodes,
    parse_wpctl_streams, resolve_pipewire_target, validate_audio_target,
};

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

async fn run_cmd_stdout(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .await
        .map_err(|e| {
            audio_err(
                "LINUX_AUDIO_CMD_FAILED",
                format!("Failed to execute `{program}`: {e}"),
                true,
            )
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(audio_err(
            "LINUX_AUDIO_CMD_ERROR",
            format!("`{program}` exited with {}: {stderr}", output.status),
            true,
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub async fn list_devices_async() -> Result<Vec<AudioDeviceInfo>> {
    let default_source = run_cmd_stdout("pactl", &["get-default-source"])
        .await
        .ok()
        .map(|s| s.trim().to_string());
    let output = run_cmd_stdout("pactl", &["list", "sources"]).await?;
    Ok(parse_pactl_sources(&output, default_source.as_deref()))
}

pub async fn list_processes_async() -> Result<Vec<AudioProcessInfo>> {
    if let Ok(output) = run_cmd_stdout("pw-cli", &["ls", "Node"]).await {
        let nodes = parse_pw_cli_nodes(&output);
        let stream_procs: Vec<AudioProcessInfo> = nodes
            .into_iter()
            .filter(|n| n.is_audio_stream)
            .map(|n| AudioProcessInfo {
                pid: n.pid.unwrap_or(n.node_id),
                name: n.name,
            })
            .collect();
        if !stream_procs.is_empty() {
            return Ok(stream_procs);
        }
    }
    if let Ok(output) = run_cmd_stdout("pactl", &["list", "sink-inputs"]).await {
        let procs = parse_pactl_sink_inputs(&output);
        if !procs.is_empty() {
            return Ok(procs);
        }
    }
    if let Ok(output) = run_cmd_stdout("wpctl", &["status"]).await {
        let streams = parse_wpctl_streams(&output);
        return Ok(streams
            .into_iter()
            .map(|(node_id, name)| AudioProcessInfo { pid: node_id, name })
            .collect());
    }
    Ok(Vec::new())
}

pub async fn start_capture_async(
    config: AudioCaptureConfig,
    frame_tx: mpsc::Sender<AudioFrame>,
    cancel: CancellationToken,
) -> Result<()> {
    match config.mode {
        AudioMode::SystemAudio => {
            let source = config
                .system_device_id
                .unwrap_or_else(|| "@DEFAULT_MONITOR@".to_string());
            capture_single_source(&source, false, config.chunk_ms, frame_tx, cancel).await
        }
        AudioMode::Microphone => {
            let source = config
                .mic_device_id
                .unwrap_or_else(|| "@DEFAULT_SOURCE@".to_string());
            capture_single_source(&source, false, config.chunk_ms, frame_tx, cancel).await
        }
        AudioMode::ApplicationProcess { pid, .. } => {
            let target = if let Ok(output) = run_cmd_stdout("pw-cli", &["ls", "Node"]).await {
                let nodes = parse_pw_cli_nodes(&output);
                resolve_pipewire_target(&nodes, pid).unwrap_or_else(|| pid.to_string())
            } else {
                pid.to_string()
            };
            capture_single_source(&target, true, config.chunk_ms, frame_tx, cancel).await
        }
        AudioMode::Combined => run_combined_capture(config, frame_tx, cancel).await,
    }
}

async fn spawn_pcm_reader(target: &str, require_pw_record: bool) -> Result<tokio::process::Child> {
    validate_audio_target(target)
        .map_err(|msg| audio_err("LINUX_AUDIO_INVALID_TARGET", msg, false))?;

    if require_pw_record {
        return Command::new("pw-record")
            .args([
                "--raw",
                "--rate",
                &GEMINI_INPUT_SAMPLE_RATE.to_string(),
                "--channels",
                "1",
                "--format",
                "s16",
                "--target",
                target,
                "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| {
                audio_err(
                    "LINUX_PW_RECORD_UNAVAILABLE",
                    format!(
                        "Per-application audio capture requires PipeWire `pw-record` for target '{target}': {e}"
                    ),
                    true,
                )
            });
    }

    // Standard PulseAudio / PipeWire-Pulse raw capture
    Command::new("parec")
        .args([
            "--raw",
            "--rate=16000",
            "--channels=1",
            "--format=s16le",
            "-d",
            target,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            audio_err(
                "LINUX_AUDIO_SPAWN_FAILED",
                format!("Failed to start parec for '{target}': {e}"),
                true,
            )
        })
}

async fn capture_single_source(
    target: &str,
    require_pw_record: bool,
    chunk_ms: u32,
    frame_tx: mpsc::Sender<AudioFrame>,
    cancel: CancellationToken,
) -> Result<()> {
    let mut child = spawn_pcm_reader(target, require_pw_record).await?;
    let mut stdout = child.stdout.take().ok_or_else(|| {
        audio_err(
            "LINUX_AUDIO_PIPE",
            "Capture process stdout unavailable",
            true,
        )
    })?;

    info!("Started Linux audio capture on target '{target}'");
    let mut pipeline = AudioPipeline::new(chunk_ms);
    let mut buf = vec![0u8; 2560];
    let mut samples = Vec::with_capacity(1280);
    let mut carry: Option<u8> = None;

    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                debug!("Linux audio capture cancelled");
                break;
            }
            res = stdout.read(&mut buf) => {
                match res {
                    Ok(0) => {
                        warn!("Linux audio capture stream EOF on '{target}'");
                        break;
                    }
                    Ok(n) => {
                        decode_s16le_with_carry(&buf[..n], &mut carry, &mut samples);
                        if !samples.is_empty()
                            && !pipeline.push_and_send(&samples, now_epoch_ms(), &frame_tx)
                        {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = child.kill().await;
                        let _ = child.wait().await;
                        return Err(audio_err(
                            "LINUX_AUDIO_READ_ERROR",
                            format!("Audio read failed: {e}"),
                            true,
                        ));
                    }
                }
            }
        }
    }

    let _ = child.kill().await;
    let _ = child.wait().await;
    Ok(())
}

async fn run_combined_capture(
    config: AudioCaptureConfig,
    frame_tx: mpsc::Sender<AudioFrame>,
    cancel: CancellationToken,
) -> Result<()> {
    let sys_target = config
        .system_device_id
        .unwrap_or_else(|| "@DEFAULT_MONITOR@".to_string());
    let mic_target = config
        .mic_device_id
        .unwrap_or_else(|| "@DEFAULT_SOURCE@".to_string());

    let (sys_tx, mut sys_rx) = mpsc::channel::<Vec<i16>>(32);
    let (mic_tx, mut mic_rx) = mpsc::channel::<Vec<i16>>(32);

    let child_cancel = cancel.child_token();
    let sys_cancel = child_cancel.clone();
    let mic_cancel = child_cancel.clone();

    let sys_task =
        tokio::spawn(async move { stream_raw_pcm(&sys_target, sys_tx, sys_cancel).await });
    let mic_task =
        tokio::spawn(async move { stream_raw_pcm(&mic_target, mic_tx, mic_cancel).await });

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

    let sys_res = sys_task.await.map_err(|e| EchoError::Internal {
        message: format!("Linux system capture task panicked: {e}"),
    })?;
    let mic_res = mic_task.await.map_err(|e| EchoError::Internal {
        message: format!("Linux microphone capture task panicked: {e}"),
    })?;

    sys_res?;
    mic_res?;
    Ok(())
}

async fn stream_raw_pcm(
    target: &str,
    pcm_tx: mpsc::Sender<Vec<i16>>,
    cancel: CancellationToken,
) -> Result<()> {
    let mut child = spawn_pcm_reader(target, false).await?;
    let mut stdout = child.stdout.take().ok_or_else(|| {
        audio_err(
            "LINUX_AUDIO_PIPE",
            "Capture process stdout unavailable",
            true,
        )
    })?;
    let mut buf = vec![0u8; 1280];
    let mut carry: Option<u8> = None;

    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            res = stdout.read(&mut buf) => {
                match res {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut samples = Vec::with_capacity(n.div_ceil(2));
                        decode_s16le_with_carry(&buf[..n], &mut carry, &mut samples);
                        if !samples.is_empty() {
                            match pcm_tx.try_send(samples) {
                                Ok(()) | Err(mpsc::error::TrySendError::Full(_)) => {}
                                Err(mpsc::error::TrySendError::Closed(_)) => break,
                            }
                        }
                    }
                    Err(e) => {
                        let _ = child.kill().await;
                        let _ = child.wait().await;
                        return Err(audio_err(
                            "LINUX_AUDIO_READ_ERROR",
                            format!("Audio read failed: {e}"),
                            true,
                        ));
                    }
                }
            }
        }
    }

    let _ = child.kill().await;
    let _ = child.wait().await;
    Ok(())
}
