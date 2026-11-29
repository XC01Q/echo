pub mod context;
pub mod models;
pub mod vad;
pub mod wav;
pub mod whisper;

pub use context::{
    ContextConfig, ConversationContextManager, ConversationTurn, DetectionResult, IntentKind,
    QuestionDetector, TranscriptDecision, normalize_dedup_key,
};
pub use models::{
    DownloadProgress, ModelManager, ModelStatus, Sha256Hasher, WhisperModelCatalog,
    WhisperModelInfo, sha256_file_hex, sha256_hex, validate_model_download_url,
};
pub use vad::{SpeechSegmenter, VAD_SAMPLE_RATE, VadEvent, compute_zero_crossing_rate};
pub use wav::{MultipartFormBuilder, WAV_HEADER_BYTES, encode_wav_pcm16};
pub use whisper::{
    DEFAULT_WHISPER_SERVER_URL, WhisperCliConfig, WhisperCliStt, WhisperServerConfig,
    WhisperServerStt, sanitize_whisper_transcript, validate_loopback_stt_url,
};
#[cfg(any(test, feature = "test-helpers"))]
pub use whisper::{MockLocalStt, MockSttResponse};
