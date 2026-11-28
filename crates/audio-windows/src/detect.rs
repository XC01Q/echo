//! Device classification helpers for Windows audio endpoints (Bluetooth HFP, USB interfaces).

/// Detect whether an endpoint name/description indicates a Bluetooth Hands-Free Profile (HFP/HSP)
/// endpoint, which typically operates at 8 kHz or 16 kHz mono and degrades stereo A2DP playback if opened.
pub fn is_bluetooth_hfp(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("hands-free")
        || lower.contains("hands free")
        || lower.contains("hfp")
        || lower.contains("ag audio")
        || (lower.contains("bluetooth") && (lower.contains("headset") || lower.contains("mic")))
}

/// Detect whether an endpoint name/description indicates a USB audio interface
/// (e.g., TASCAM US-122L, Focusrite Scarlett, Steinberg UR, Blue Yeti, etc.).
pub fn is_usb_audio_interface(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("usb")
        || lower.contains("tascam")
        || lower.contains("us-122")
        || lower.contains("us-144")
        || lower.contains("scarlett")
        || lower.contains("focusrite")
        || lower.contains("behringer")
        || lower.contains("steinberg")
        || lower.contains("audiobox")
        || lower.contains("dac")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bluetooth_hfp_detection() {
        assert!(is_bluetooth_hfp("Headset (WH-1000XM5 Hands-Free AG Audio)"));
        assert!(is_bluetooth_hfp("AirPods Pro Hands Free"));
        assert!(is_bluetooth_hfp("Jabra Evolve2 HFP"));
        assert!(is_bluetooth_hfp("Bluetooth Headset Mic"));
        assert!(!is_bluetooth_hfp("Headphones (WH-1000XM5 Stereo)"));
        assert!(!is_bluetooth_hfp("Realtek High Definition Audio"));
    }

    #[test]
    fn test_usb_audio_interface_detection() {
        assert!(is_usb_audio_interface("Line (TASCAM US-122L)"));
        assert!(is_usb_audio_interface(
            "Analogue 1 + 2 (Focusrite USB Audio)"
        ));
        assert!(is_usb_audio_interface("Microphone (USB Audio Device)"));
        assert!(is_usb_audio_interface("Schiit Modi DAC"));
        assert!(!is_usb_audio_interface("Speakers (Realtek(R) Audio)"));
    }
}
