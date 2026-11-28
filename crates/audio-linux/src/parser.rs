//! Parsers for Linux `pactl`, `wpctl`, and `pw-cli` output, plus target/PCM helpers.

use echo_core::{AudioDeviceInfo, AudioDeviceKind, AudioProcessInfo};

/// Validate a PipeWire / PulseAudio device or node target string before passing it to CLI tools.
///
/// Rejects empty strings, leading `-` (CLI flag injection), and ASCII control characters.
pub fn validate_audio_target(target: &str) -> Result<(), String> {
    if target.is_empty() {
        return Err("Audio target cannot be empty".to_string());
    }
    if target.starts_with('-') {
        return Err(format!(
            "Invalid audio target '{target}': cannot start with '-'"
        ));
    }
    if target.chars().any(|c| c.is_control()) {
        return Err("Invalid audio target: contains control characters".to_string());
    }
    Ok(())
}

/// Decode `s16le` bytes into `i16` samples while preserving an odd trailing byte in `carry`
/// across pipe `read()` boundaries so 16-bit PCM alignment is never lost.
pub fn decode_s16le_with_carry(bytes: &[u8], carry: &mut Option<u8>, out: &mut Vec<i16>) {
    out.clear();
    if bytes.is_empty() {
        return;
    }
    out.reserve(bytes.len().div_ceil(2));
    let mut idx = 0usize;
    if let Some(prev) = carry.take() {
        out.push(i16::from_le_bytes([prev, bytes[0]]));
        idx = 1;
    }
    let rem = &bytes[idx..];
    for &pair in rem.as_chunks::<2>().0 {
        out.push(i16::from_le_bytes(pair));
    }
    if rem.len() % 2 == 1 {
        *carry = Some(rem[rem.len() - 1]);
    }
}

/// PipeWire node metadata parsed from `pw-cli ls Node` or `pw-cli list-objects Node`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipeWireNodeInfo {
    pub node_id: u32,
    pub pid: Option<u32>,
    pub name: String,
    pub is_audio_stream: bool,
}

/// Parse `pw-cli ls Node` / `pw-cli list-objects Node` output into PipeWire node records.
pub fn parse_pw_cli_nodes(output: &str) -> Vec<PipeWireNodeInfo> {
    let mut nodes = Vec::new();
    let mut current_id: Option<u32> = None;
    let mut current_pid: Option<u32> = None;
    let mut current_app: Option<String> = None;
    let mut current_node_name: Option<String> = None;
    let mut is_audio_stream = false;

    let flush = |nodes: &mut Vec<PipeWireNodeInfo>,
                 node_id: &mut Option<u32>,
                 pid: &mut Option<u32>,
                 app: &mut Option<String>,
                 node_name: &mut Option<String>,
                 is_stream: &mut bool| {
        if let Some(id) = node_id.take() {
            let name = app
                .take()
                .or_else(|| node_name.take())
                .unwrap_or_else(|| format!("node-{id}"));
            nodes.push(PipeWireNodeInfo {
                node_id: id,
                pid: pid.take(),
                name,
                is_audio_stream: *is_stream,
            });
        }
        *pid = None;
        *app = None;
        *node_name = None;
        *is_stream = false;
    };

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("id ") {
            if let Some(id_str) = rest.split(',').next()
                && let Ok(id) = id_str.trim().parse::<u32>()
            {
                flush(
                    &mut nodes,
                    &mut current_id,
                    &mut current_pid,
                    &mut current_app,
                    &mut current_node_name,
                    &mut is_audio_stream,
                );
                current_id = Some(id);
            }
        } else if let Some(val) = line.strip_prefix("application.process.id =") {
            if let Ok(p) = val.trim().trim_matches('"').parse::<u32>() {
                current_pid = Some(p);
            }
        } else if let Some(val) = line.strip_prefix("application.name =") {
            current_app = Some(val.trim().trim_matches('"').to_string());
        } else if let Some(val) = line.strip_prefix("node.name =") {
            current_node_name = Some(val.trim().trim_matches('"').to_string());
        } else if let Some(val) = line.strip_prefix("media.class =") {
            let cls = val.trim().trim_matches('"');
            if cls.contains("Stream/Output/Audio") {
                is_audio_stream = true;
            }
        }
    }

    flush(
        &mut nodes,
        &mut current_id,
        &mut current_pid,
        &mut current_app,
        &mut current_node_name,
        &mut is_audio_stream,
    );

    nodes
}

/// Resolve an OS PID or PipeWire node ID to a PipeWire `node_id` string for `pw-record --target`.
pub fn resolve_pipewire_target(nodes: &[PipeWireNodeInfo], pid_or_node: u32) -> Option<String> {
    if let Some(n) = nodes
        .iter()
        .find(|n| n.is_audio_stream && n.pid == Some(pid_or_node))
    {
        return Some(n.node_id.to_string());
    }
    if let Some(n) = nodes.iter().find(|n| n.node_id == pid_or_node) {
        return Some(n.node_id.to_string());
    }
    None
}

/// Parse `pactl list sources` output into [`AudioDeviceInfo`] entries.
///
/// Detects `.monitor` sources as [`AudioDeviceKind::MonitorSource`], Bluetooth HFP/HSP
/// endpoints (`headset-head-unit`, `handsfree`, `hfp`, `bluez` mic), and USB audio interfaces.
pub fn parse_pactl_sources(
    output: &str,
    default_source_name: Option<&str>,
) -> Vec<AudioDeviceInfo> {
    let mut devices = Vec::new();
    let mut current_id: Option<String> = None;
    let mut current_desc: Option<String> = None;
    let mut current_rate: u32 = 48_000;
    let mut current_channels: u16 = 2;

    let flush = |devices: &mut Vec<AudioDeviceInfo>,
                 id: &mut Option<String>,
                 desc: &mut Option<String>,
                 rate: &mut u32,
                 channels: &mut u16| {
        if let Some(dev_id) = id.take() {
            let name = desc.take().unwrap_or_else(|| dev_id.clone());
            let lower_id = dev_id.to_ascii_lowercase();
            let lower_name = name.to_ascii_lowercase();

            let kind = if lower_id.ends_with(".monitor") || lower_name.contains("monitor of") {
                AudioDeviceKind::MonitorSource
            } else {
                AudioDeviceKind::Microphone
            };

            let is_bluetooth_hfp = lower_id.contains("headset-head-unit")
                || lower_id.contains("handsfree")
                || lower_name.contains("hands-free")
                || lower_name.contains("hfp")
                || (lower_id.contains("bluez") && kind == AudioDeviceKind::Microphone);

            let is_usb_interface = lower_id.contains("usb-")
                || lower_name.contains("usb")
                || lower_name.contains("tascam")
                || lower_name.contains("scarlett")
                || lower_name.contains("focusrite");

            let is_default = default_source_name.is_some_and(|d| d == dev_id);

            devices.push(AudioDeviceInfo {
                id: dev_id,
                name,
                kind,
                is_default,
                is_bluetooth_hfp,
                is_usb_interface,
                sample_rate: *rate,
                channels: *channels,
            });
        } else {
            *desc = None;
        }
        *rate = 48_000;
        *channels = 2;
    };

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.starts_with("Source #") {
            flush(
                &mut devices,
                &mut current_id,
                &mut current_desc,
                &mut current_rate,
                &mut current_channels,
            );
        } else if let Some(val) = line.strip_prefix("Name:") {
            current_id = Some(val.trim().to_string());
        } else if let Some(val) = line.strip_prefix("Description:") {
            current_desc = Some(val.trim().to_string());
        } else if let Some(val) = line.strip_prefix("Sample Specification:") {
            let (r, ch) = parse_sample_spec(val.trim());
            current_rate = r;
            current_channels = ch;
        }
    }

    flush(
        &mut devices,
        &mut current_id,
        &mut current_desc,
        &mut current_rate,
        &mut current_channels,
    );

    devices
}

fn parse_sample_spec(spec: &str) -> (u32, u16) {
    let mut rate = 48_000;
    let mut channels = 2;
    for token in spec.split_whitespace() {
        if let Some(ch_str) = token.strip_suffix("ch") {
            if let Ok(ch) = ch_str.parse::<u16>() {
                channels = ch.max(1);
            }
        } else if let Some(hz_str) = token.strip_suffix("Hz")
            && let Ok(r) = hz_str.parse::<u32>()
        {
            rate = r.max(8_000);
        }
    }
    (rate, channels)
}

/// Parse `pactl list sink-inputs` output into [`AudioProcessInfo`] entries
/// for active PipeWire/PulseAudio playback applications.
pub fn parse_pactl_sink_inputs(output: &str) -> Vec<AudioProcessInfo> {
    let mut procs = Vec::new();
    let mut current_pid: Option<u32> = None;
    let mut current_app: Option<String> = None;
    let mut current_bin: Option<String> = None;

    let flush = |procs: &mut Vec<AudioProcessInfo>,
                 pid: &mut Option<u32>,
                 app: &mut Option<String>,
                 bin: &mut Option<String>| {
        if let Some(p) = pid.take() {
            let name = app
                .take()
                .or_else(|| bin.take())
                .unwrap_or_else(|| format!("pid-{p}"));
            if !procs.iter().any(|existing| existing.pid == p) {
                procs.push(AudioProcessInfo { pid: p, name });
            }
        }
        *app = None;
        *bin = None;
    };

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.starts_with("Sink Input #") {
            flush(
                &mut procs,
                &mut current_pid,
                &mut current_app,
                &mut current_bin,
            );
        } else if let Some(val) = line.strip_prefix("application.process.id =") {
            if let Ok(p) = val.trim().trim_matches('"').parse::<u32>() {
                current_pid = Some(p);
            }
        } else if let Some(val) = line.strip_prefix("application.name =") {
            current_app = Some(val.trim().trim_matches('"').to_string());
        } else if let Some(val) = line.strip_prefix("application.process.binary =") {
            current_bin = Some(val.trim().trim_matches('"').to_string());
        }
    }

    flush(
        &mut procs,
        &mut current_pid,
        &mut current_app,
        &mut current_bin,
    );
    procs
}

/// Parse `wpctl status` Streams section to discover active PipeWire audio streams
/// when `pactl` is unavailable.
pub fn parse_wpctl_streams(output: &str) -> Vec<(u32, String)> {
    let mut streams = Vec::new();
    let mut in_audio_streams = false;

    for raw_line in output.lines() {
        let trimmed = raw_line.trim();
        if trimmed == "Audio" {
            in_audio_streams = false;
            continue;
        }
        if trimmed.ends_with("Streams:") {
            in_audio_streams = true;
            continue;
        }
        if trimmed.starts_with("Video") || trimmed.starts_with("Settings") {
            in_audio_streams = false;
            continue;
        }
        if !in_audio_streams {
            continue;
        }

        // Typical line: "   74. Firefox                         " or "   *  74. Spotify [active]"
        let cleaned = trimmed.trim_start_matches('*').trim();
        if let Some((id_part, rest)) = cleaned.split_once('.')
            && let Ok(node_id) = id_part.trim().parse::<u32>()
        {
            let name = rest.split('[').next().unwrap_or(rest).trim().to_string();
            if !name.is_empty() {
                streams.push((node_id, name));
            }
        }
    }

    streams
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_pactl_sources() {
        let sample = r#"
Source #42
	State: RUNNING
	Name: alsa_output.pci-0000_00_1f.3.analog-stereo.monitor
	Description: Monitor of Built-in Audio Analog Stereo
	Sample Specification: float32le 2ch 48000Hz

Source #43
	State: SUSPENDED
	Name: alsa_input.usb-TASCAM_US-122L-00.analog-stereo
	Description: TASCAM US-122L Analog Stereo
	Sample Specification: s16le 2ch 44100Hz

Source #44
	State: IDLE
	Name: bluez_input.00_11_22_33_44_55.headset-head-unit
	Description: WH-1000XM5 Hands-Free
	Sample Specification: s16le 1ch 16000Hz
"#;
        let devices = parse_pactl_sources(
            sample,
            Some("alsa_input.usb-TASCAM_US-122L-00.analog-stereo"),
        );
        assert_eq!(devices.len(), 3);

        assert_eq!(devices[0].kind, AudioDeviceKind::MonitorSource);
        assert_eq!(devices[0].sample_rate, 48_000);
        assert_eq!(devices[0].channels, 2);
        assert!(!devices[0].is_default);

        assert_eq!(devices[1].kind, AudioDeviceKind::Microphone);
        assert!(devices[1].is_default);
        assert!(devices[1].is_usb_interface);
        assert_eq!(devices[1].sample_rate, 44_100);

        assert_eq!(devices[2].kind, AudioDeviceKind::Microphone);
        assert!(devices[2].is_bluetooth_hfp);
        assert_eq!(devices[2].sample_rate, 16_000);
        assert_eq!(devices[2].channels, 1);
    }

    #[test]
    fn test_parse_pactl_sink_inputs() {
        let sample = r#"
Sink Input #101
	Properties:
		application.name = "Firefox"
		application.process.id = "4242"
		application.process.binary = "firefox"

Sink Input #102
	Properties:
		application.name = "Zoom"
		application.process.id = "9001"
"#;
        let procs = parse_pactl_sink_inputs(sample);
        assert_eq!(procs.len(), 2);
        assert_eq!(
            procs[0],
            AudioProcessInfo {
                pid: 4242,
                name: "Firefox".into()
            }
        );
        assert_eq!(
            procs[1],
            AudioProcessInfo {
                pid: 9001,
                name: "Zoom".into()
            }
        );
    }

    #[test]
    fn test_parse_wpctl_streams() {
        let sample = r#"
Audio
 ├─ Devices:
 │      40. Built-in Audio
 └─ Streams:
        74. Firefox
            75. output_FL > Speaker:playback_FL [active]
        88. Spotify [active]
Video
 └─ Devices:
"#;
        let streams = parse_wpctl_streams(sample);
        assert!(streams.contains(&(74, "Firefox".to_string())));
        assert!(streams.contains(&(88, "Spotify".to_string())));
    }

    #[test]
    fn test_validate_audio_target_rejects_flags_and_control() {
        assert!(validate_audio_target("@DEFAULT_MONITOR@").is_ok());
        assert!(validate_audio_target("74").is_ok());
        assert!(validate_audio_target("").is_err());
        assert!(validate_audio_target("--help").is_err());
        assert!(validate_audio_target("-d").is_err());
        assert!(validate_audio_target("bad\ntarget").is_err());
    }

    #[test]
    fn test_decode_s16le_with_carry_preserves_alignment() {
        let samples = [1000i16, -2000, 3000];
        let mut raw = Vec::new();
        for s in samples {
            raw.extend_from_slice(&s.to_le_bytes());
        }

        let mut carry = None;
        let mut out = Vec::new();
        let mut combined = Vec::new();

        // Split at odd byte boundary (3 bytes, then 3 bytes)
        decode_s16le_with_carry(&raw[..3], &mut carry, &mut out);
        combined.extend_from_slice(&out);
        assert_eq!(carry, Some(raw[2]));

        decode_s16le_with_carry(&raw[3..], &mut carry, &mut out);
        combined.extend_from_slice(&out);
        assert_eq!(carry, None);
        assert_eq!(combined, samples);
    }

    #[test]
    fn test_parse_pw_cli_nodes_and_resolve_target() {
        let sample = r#"
	id 74, type PipeWire:Interface:Node/3
		object.serial = "120"
		application.name = "Firefox"
		application.process.id = "4242"
		node.name = "Firefox"
		media.class = "Stream/Output/Audio"
"#;
        let nodes = parse_pw_cli_nodes(sample);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].node_id, 74);
        assert_eq!(nodes[0].pid, Some(4242));
        assert!(nodes[0].is_audio_stream);
        assert_eq!(resolve_pipewire_target(&nodes, 4242).as_deref(), Some("74"));
        assert_eq!(resolve_pipewire_target(&nodes, 74).as_deref(), Some("74"));
    }
}
