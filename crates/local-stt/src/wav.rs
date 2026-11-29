use echo_core::{EchoError, Result};
use uuid::Uuid;

/// Standard 44-byte RIFF/WAVE PCM header size.
pub const WAV_HEADER_BYTES: usize = 44;

/// Encode mono 16-bit signed little-endian PCM samples into an in-memory RIFF/WAVE file.
///
/// Header format:
/// - `RIFF` chunk descriptor (`chunk_size = 36 + data_bytes`)
/// - `WAVE` format
/// - `fmt ` subchunk (16 bytes, PCM format = `1`, channels = `1`, `sample_rate`, `byte_rate = sample_rate * 2`, `block_align = 2`, `bits_per_sample = 16`)
/// - `data` subchunk (`data_bytes = pcm_i16.len() * 2`) followed by LE `i16` samples.
pub fn encode_wav_pcm16(pcm_i16: &[i16], sample_rate: u32) -> Result<Vec<u8>> {
    if sample_rate == 0 {
        return Err(EchoError::Configuration {
            message: "WAV sample rate must be greater than 0.".to_string(),
        });
    }

    let num_channels: u16 = 1;
    let bits_per_sample: u16 = 16;
    let block_align: u16 = num_channels * (bits_per_sample / 8);
    let byte_rate: u32 = sample_rate
        .checked_mul(u32::from(block_align))
        .ok_or_else(|| EchoError::Configuration {
            message: "WAV byte rate overflow for sample rate.".to_string(),
        })?;

    let data_bytes_usize =
        pcm_i16
            .len()
            .checked_mul(2)
            .ok_or_else(|| EchoError::Configuration {
                message: "WAV data size overflow.".to_string(),
            })?;
    let data_bytes = u32::try_from(data_bytes_usize).map_err(|_| EchoError::Configuration {
        message: "WAV payload exceeds 4 GiB RIFF limit.".to_string(),
    })?;
    let riff_chunk_size =
        36u32
            .checked_add(data_bytes)
            .ok_or_else(|| EchoError::Configuration {
                message: "WAV RIFF chunk size exceeds u32 limit.".to_string(),
            })?;

    let mut out = Vec::with_capacity(WAV_HEADER_BYTES + data_bytes_usize);
    // RIFF header
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_chunk_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    // fmt  subchunk
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // Subchunk1Size (16 for PCM)
    out.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat (1 = PCM)
    out.extend_from_slice(&num_channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    // data subchunk
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for &sample in pcm_i16 {
        out.extend_from_slice(&sample.to_le_bytes());
    }

    Ok(out)
}

/// Pure-Rust RFC 7578 `multipart/form-data` request body builder (zero extra HTTP crates).
#[derive(Debug, Clone)]
pub struct MultipartFormBuilder {
    boundary: String,
    body: Vec<u8>,
}

impl Default for MultipartFormBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl MultipartFormBuilder {
    /// Create a builder with a fresh UUID-backed RFC 2046 boundary token.
    pub fn new() -> Self {
        let boundary = format!("----EchoMultipart{}", Uuid::new_v4().simple());
        Self {
            boundary,
            body: Vec::new(),
        }
    }

    /// Create a builder with a caller-specified boundary (sanitized to RFC 2046 safe characters).
    pub fn with_boundary(boundary: impl Into<String>) -> Self {
        let cleaned: String = boundary
            .into()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .take(70)
            .collect();
        let boundary = if cleaned.is_empty() {
            format!("----EchoMultipart{}", Uuid::new_v4().simple())
        } else {
            cleaned
        };
        Self {
            boundary,
            body: Vec::new(),
        }
    }

    /// Return the full `Content-Type` header value including the boundary parameter.
    pub fn content_type(&self) -> String {
        format!("multipart/form-data; boundary={}", self.boundary)
    }

    /// Append a UTF-8 form text field.
    pub fn field(mut self, name: &str, value: &str) -> Self {
        let safe_name = sanitize_header_param(name);
        self.body.extend_from_slice(b"--");
        self.body.extend_from_slice(self.boundary.as_bytes());
        self.body.extend_from_slice(b"\r\n");
        self.body
            .extend_from_slice(b"Content-Disposition: form-data; name=\"");
        self.body.extend_from_slice(safe_name.as_bytes());
        self.body.extend_from_slice(b"\"\r\n\r\n");
        self.body.extend_from_slice(value.as_bytes());
        self.body.extend_from_slice(b"\r\n");
        self
    }

    /// Append a binary file part with filename and MIME content type.
    pub fn file_part(
        mut self,
        name: &str,
        filename: &str,
        content_type: &str,
        data: &[u8],
    ) -> Self {
        let safe_name = sanitize_header_param(name);
        let safe_filename = sanitize_header_param(filename);
        let safe_ct = sanitize_header_value(content_type);

        self.body.extend_from_slice(b"--");
        self.body.extend_from_slice(self.boundary.as_bytes());
        self.body.extend_from_slice(b"\r\n");
        self.body
            .extend_from_slice(b"Content-Disposition: form-data; name=\"");
        self.body.extend_from_slice(safe_name.as_bytes());
        self.body.extend_from_slice(b"\"; filename=\"");
        self.body.extend_from_slice(safe_filename.as_bytes());
        self.body.extend_from_slice(b"\"\r\n");
        self.body.extend_from_slice(b"Content-Type: ");
        self.body.extend_from_slice(safe_ct.as_bytes());
        self.body.extend_from_slice(b"\r\n\r\n");
        self.body.extend_from_slice(data);
        self.body.extend_from_slice(b"\r\n");
        self
    }

    /// Finalize the multipart payload with the closing boundary delimiter and return
    /// `(content_type_header, body_bytes)`.
    pub fn finish(mut self) -> (String, Vec<u8>) {
        self.body.extend_from_slice(b"--");
        self.body.extend_from_slice(self.boundary.as_bytes());
        self.body.extend_from_slice(b"--\r\n");
        let ct = self.content_type();
        (ct, self.body)
    }
}

fn sanitize_header_param(input: &str) -> String {
    input
        .chars()
        .filter(|&c| !matches!(c, '\r' | '\n' | '"' | '\\'))
        .collect()
}

fn sanitize_header_value(input: &str) -> String {
    input
        .chars()
        .filter(|&c| !matches!(c, '\r' | '\n'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_wav_pcm16_writes_exact_riff_wave_fmt_data_headers() {
        let samples: Vec<i16> = vec![0, 1000, -1000, i16::MAX, i16::MIN];
        let wav = encode_wav_pcm16(&samples, 16_000).expect("valid wav");

        let expected_data_bytes = (samples.len() * 2) as u32;
        assert_eq!(wav.len(), WAV_HEADER_BYTES + expected_data_bytes as usize);

        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()),
            36 + expected_data_bytes
        );
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u32::from_le_bytes(wav[16..20].try_into().unwrap()), 16);
        assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1); // PCM
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1); // mono
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u32::from_le_bytes(wav[28..32].try_into().unwrap()), 32_000); // byte_rate
        assert_eq!(u16::from_le_bytes(wav[32..34].try_into().unwrap()), 2); // block_align
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16); // bits_per_sample
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(
            u32::from_le_bytes(wav[40..44].try_into().unwrap()),
            expected_data_bytes
        );

        // Verify exact little-endian sample encoding.
        for (idx, &sample) in samples.iter().enumerate() {
            let offset = WAV_HEADER_BYTES + idx * 2;
            let decoded = i16::from_le_bytes([wav[offset], wav[offset + 1]]);
            assert_eq!(decoded, sample);
        }
    }

    #[test]
    fn encode_wav_pcm16_rejects_zero_sample_rate() {
        assert!(encode_wav_pcm16(&[0, 1], 0).is_err());
    }

    #[test]
    fn multipart_form_builder_produces_valid_rfc7578_payload() {
        let wav = encode_wav_pcm16(&[123, -456], 16_000).unwrap();
        let (ct, body) = MultipartFormBuilder::with_boundary("TestBoundary123")
            .file_part("file", "audio.wav", "audio/wav", &wav)
            .field("response_format", "json")
            .field("temperature", "0.0")
            .field("language", "uk")
            .finish();

        assert_eq!(ct, "multipart/form-data; boundary=TestBoundary123");

        let body_lossy = String::from_utf8_lossy(&body);
        assert!(body_lossy.starts_with("--TestBoundary123\r\n"));
        assert!(body_lossy.contains(
            "Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        ));
        assert!(body_lossy.contains(
            "--TestBoundary123\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\njson\r\n"
        ));
        assert!(body_lossy.contains(
            "--TestBoundary123\r\nContent-Disposition: form-data; name=\"temperature\"\r\n\r\n0.0\r\n"
        ));
        assert!(body_lossy.contains(
            "--TestBoundary123\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\nuk\r\n"
        ));
        assert!(body_lossy.ends_with("--TestBoundary123--\r\n"));

        // Verify exact binary WAV bytes are embedded unmodified.
        assert!(body.windows(wav.len()).any(|w| w == wav.as_slice()));
    }
}
