pub mod convert;
pub mod metrics;
pub mod mixer;
pub mod pipeline;
pub mod resample;

pub use convert::{
    downmix_to_mono_f32, downmix_to_mono_i16, f32_slice_to_i16, f32_to_i16, i16_slice_to_f32,
    i24_lsb_in_i32_slice_to_i16, i24_lsb_in_i32_to_i16, i24_msb_in_i32_slice_to_i16,
    i24_msb_in_i32_to_i16,
};
pub use metrics::{
    AudioMetrics, DEFAULT_SILENCE_THRESHOLD, analyze_i16, compute_rms_peak_f32,
    compute_rms_peak_i16, is_silent,
};
pub use mixer::{CombinedMixer, MixerConfig, soft_clip_f32};
pub use pipeline::{AudioPipeline, BoundedFrameQueue, PipelineStats};
pub use resample::StreamingResampler;
