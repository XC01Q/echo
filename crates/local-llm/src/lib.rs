pub mod hardware;
pub mod models;

pub use hardware::{
    BudgetSeverity, HardwareProfile, MemoryBudgetCheck, OS_HEADROOM_MB, VulkanDeviceInfo,
    VulkanDeviceType, check_offline_memory_budget, detect_hardware_profile, evaluate_memory_budget,
    is_amd_radeon_780m_name,
};
pub use models::{
    GGUF_MAGIC, LlmModelCatalog, LlmModelManager, LocalLlmModelEntry, MAX_GGUF_DOWNLOAD_BYTES,
    MAX_GGUF_IMPORT_BYTES, ModelSource, validate_gguf_header_bytes,
};
