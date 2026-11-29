use ash::vk;
use echo_core::PerformancePreset;
use serde::{Deserialize, Serialize};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

/// Minimum system RAM reserved for OS + desktop shell + Echo UI (4 GiB).
pub const OS_HEADROOM_MB: u64 = 4_096;
/// Maximum share of total RAM dedicated to local AI models in Balanced/Custom presets (60%).
pub const MAX_AI_RAM_PCT: u64 = 60;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum VulkanDeviceType {
    IntegratedGpu,
    DiscreteGpu,
    Cpu,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VulkanDeviceInfo {
    pub name: String,
    pub device_type: VulkanDeviceType,
    pub vendor_id: u32,
    pub is_uma_apu: bool,
    pub is_amd_radeon_780m: bool,
    pub vulkan_api_version: String,
    pub total_heap_mb: Option<u64>,
    pub available_heap_mb: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HardwareProfile {
    pub cpu_brand: String,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub os_name: String,
    pub vulkan_available: bool,
    pub vulkan_devices: Vec<VulkanDeviceInfo>,
    pub recommended_preset: PerformancePreset,
    pub recommended_whisper_model: String,
    pub recommended_llm_quant: String,
    pub advisory_notes: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BudgetSeverity {
    Ok,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryBudgetCheck {
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub budget_limit_mb: u64,
    pub whisper_ram_mb: u64,
    pub llm_ram_mb: u64,
    pub kv_cache_mb: u64,
    pub total_ai_mb: u64,
    pub utilization_pct: f32,
    pub fits_safely: bool,
    pub severity: BudgetSeverity,
    pub message: String,
}

/// Detect whether a Vulkan device name + vendor corresponds to an AMD Radeon 780M / RDNA3 UMA iGPU.
pub fn is_amd_radeon_780m_name(vendor_id: u32, device_type: VulkanDeviceType, name: &str) -> bool {
    if vendor_id != 0x1002 || device_type != VulkanDeviceType::IntegratedGpu {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    lower.contains("780m")
        || lower.contains("phoenix")
        || lower.contains("hawk point")
        || lower.contains("gfx1103")
}

/// Inspect host CPU, RAM, and runtime Vulkan devices (without requiring a build/runtime Vulkan SDK).
pub fn detect_hardware_profile() -> HardwareProfile {
    let sys_opt = System::new_with_specifics(
        RefreshKind::nothing()
            .with_memory(MemoryRefreshKind::everything())
            .with_cpu(CpuRefreshKind::everything()),
    )
    .ok();

    let (logical_cores, cpu_brand, total_ram_mb, available_ram_mb) = match sys_opt.as_ref() {
        Some(sys) => {
            let logical = sys.cpus().len().max(1);
            let brand = sys
                .cpus()
                .first()
                .map(|c| c.brand().trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Unknown CPU".to_string());
            (
                logical,
                brand,
                sys.total_memory() / (1024 * 1024),
                sys.available_memory() / (1024 * 1024),
            )
        }
        None => (1, "Unknown CPU".to_string(), 0, 0),
    };

    let physical_cores = System::physical_core_count()
        .ok()
        .unwrap_or(logical_cores)
        .max(1);
    let os_name = System::long_os_version()
        .ok()
        .or_else(|| System::name().ok())
        .unwrap_or_else(|| std::env::consts::OS.to_string());

    let vulkan_devices = probe_vulkan_devices(available_ram_mb);
    let vulkan_available = vulkan_devices
        .iter()
        .any(|d| d.device_type != VulkanDeviceType::Cpu);

    build_hardware_profile(
        cpu_brand,
        physical_cores,
        logical_cores,
        total_ram_mb,
        available_ram_mb,
        os_name,
        vulkan_available,
        vulkan_devices,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_hardware_profile(
    cpu_brand: String,
    physical_cores: usize,
    logical_cores: usize,
    total_ram_mb: u64,
    available_ram_mb: u64,
    os_name: String,
    vulkan_available: bool,
    vulkan_devices: Vec<VulkanDeviceInfo>,
) -> HardwareProfile {
    let has_780m = vulkan_devices.iter().any(|d| d.is_amd_radeon_780m);
    let has_uma = vulkan_devices.iter().any(|d| d.is_uma_apu);
    let has_discrete = vulkan_devices
        .iter()
        .any(|d| d.device_type == VulkanDeviceType::DiscreteGpu);

    let (recommended_preset, recommended_whisper_model, recommended_llm_quant) =
        if total_ram_mb < 12_000 {
            (
                PerformancePreset::Eco,
                "ggml-small-q5_1".to_string(),
                "Q4_K_M (1.5B–3B)".to_string(),
            )
        } else if total_ram_mb < 24_000 {
            (
                PerformancePreset::Balanced,
                "ggml-large-v3-turbo-q5_0".to_string(),
                "Q4_K_M (3B)".to_string(),
            )
        } else {
            (
                PerformancePreset::Performance,
                "ggml-large-v3-turbo-q5_0".to_string(),
                "Q4_K_M (7B–8B)".to_string(),
            )
        };

    let mut advisory_notes = Vec::new();
    if has_780m {
        advisory_notes.push(
            "AMD Radeon 780M (RDNA3 UMA iGPU) detected: GPU VRAM shares system RAM. Keep Whisper + LLM + KV cache within 60% of total RAM with >= 4 GB OS headroom."
                .to_string(),
        );
    } else if has_uma {
        advisory_notes.push(
            "Unified Memory Architecture (UMA) integrated GPU detected: Vulkan device memory shares host RAM."
                .to_string(),
        );
    } else if has_discrete {
        advisory_notes.push(
            "Discrete Vulkan GPU detected: offload LLM layers via Vulkan for lower latency."
                .to_string(),
        );
    } else if !vulkan_available {
        advisory_notes.push(
            "No hardware Vulkan GPU detected; local inference will use CPU threads (choose Eco or Q4_K_M 1.5B–3B models for responsive latency)."
                .to_string(),
        );
    }

    let safe_limit = compute_budget_limit_mb(total_ram_mb, Some(recommended_preset));
    advisory_notes.push(format!(
        "Recommended safe AI memory budget: <= {safe_limit} MB out of {total_ram_mb} MB total RAM."
    ));

    HardwareProfile {
        cpu_brand,
        physical_cores,
        logical_cores,
        total_ram_mb,
        available_ram_mb,
        os_name,
        vulkan_available,
        vulkan_devices,
        recommended_preset,
        recommended_whisper_model,
        recommended_llm_quant,
        advisory_notes,
    }
}

/// Compute the maximum safe AI memory budget in MB:
/// always enforces both `<= 60% of total RAM` (50% in `Eco`) and `>= 4 GB OS headroom`.
pub fn compute_budget_limit_mb(total_ram_mb: u64, preset: Option<PerformancePreset>) -> u64 {
    let pct = match preset.unwrap_or(PerformancePreset::Balanced) {
        PerformancePreset::Eco => 50,
        PerformancePreset::Balanced
        | PerformancePreset::Performance
        | PerformancePreset::Custom => MAX_AI_RAM_PCT,
    };
    let pct_cap = total_ram_mb.saturating_mul(pct) / 100;
    let headroom_cap = total_ram_mb.saturating_sub(OS_HEADROOM_MB);
    pct_cap.min(headroom_cap)
}

/// Check live host RAM against the requested Whisper + LLM + KV cache allocation.
pub fn check_offline_memory_budget(
    whisper_ram_mb: u64,
    llm_ram_mb: u64,
    kv_cache_mb: u64,
    preset: Option<PerformancePreset>,
) -> MemoryBudgetCheck {
    let (total_ram_mb, available_ram_mb) = match System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::everything()),
    ) {
        Ok(sys) => (
            sys.total_memory() / (1024 * 1024),
            sys.available_memory() / (1024 * 1024),
        ),
        Err(_) => (0, 0),
    };
    evaluate_memory_budget(
        total_ram_mb,
        available_ram_mb,
        whisper_ram_mb,
        llm_ram_mb,
        kv_cache_mb,
        preset,
    )
}

/// Pure deterministic memory-budget evaluator (also used by unit tests).
pub fn evaluate_memory_budget(
    total_ram_mb: u64,
    available_ram_mb: u64,
    whisper_ram_mb: u64,
    llm_ram_mb: u64,
    kv_cache_mb: u64,
    preset: Option<PerformancePreset>,
) -> MemoryBudgetCheck {
    let budget_limit_mb = compute_budget_limit_mb(total_ram_mb, preset);
    let total_ai_mb = whisper_ram_mb
        .saturating_add(llm_ram_mb)
        .saturating_add(kv_cache_mb);
    let utilization_pct = if total_ram_mb > 0 {
        ((total_ai_mb as f64 / total_ram_mb as f64) * 100.0) as f32
    } else {
        100.0
    };

    let (fits_safely, severity, message) = if budget_limit_mb == 0 || total_ai_mb > budget_limit_mb
    {
        (
            false,
            BudgetSeverity::Critical,
            format!(
                "Combined AI allocation ({total_ai_mb} MB) exceeds safe 60% RAM / 4 GB OS headroom budget ({budget_limit_mb} MB). Select a smaller Whisper model or Q4_K_M 1.5B–3B LLM."
            ),
        )
    } else if total_ai_mb > available_ram_mb {
        (
            false,
            BudgetSeverity::Warning,
            format!(
                "Allocation ({total_ai_mb} MB) fits the {budget_limit_mb} MB total budget, but only {available_ram_mb} MB is currently free. Close background apps before launching."
            ),
        )
    } else if total_ai_mb * 100 >= budget_limit_mb * 85 {
        (
            true,
            BudgetSeverity::Warning,
            format!(
                "Near safe budget ceiling ({total_ai_mb} / {budget_limit_mb} MB, {utilization_pct:.1}% of total RAM)."
            ),
        )
    } else {
        (
            true,
            BudgetSeverity::Ok,
            format!(
                "Within safe UMA/RAM budget ({total_ai_mb} / {budget_limit_mb} MB, {utilization_pct:.1}% of total RAM)."
            ),
        )
    };

    MemoryBudgetCheck {
        total_ram_mb,
        available_ram_mb,
        budget_limit_mb,
        whisper_ram_mb,
        llm_ram_mb,
        kv_cache_mb,
        total_ai_mb,
        utilization_pct,
        fits_safely,
        severity,
        message,
    }
}

fn probe_vulkan_devices(available_ram_mb: u64) -> Vec<VulkanDeviceInfo> {
    // Load Vulkan loader dynamically at runtime; return empty cleanly when no ICD is installed.
    let Ok(entry) = (unsafe { ash::Entry::load() }) else {
        return Vec::new();
    };

    let app_info = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
    let create_info = vk::InstanceCreateInfo::default().application_info(&app_info);
    let Ok(instance) = (unsafe { entry.create_instance(&create_info, None) }) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    if let Ok(physical_devices) = unsafe { instance.enumerate_physical_devices() } {
        for pdev in physical_devices {
            let props = unsafe { instance.get_physical_device_properties(pdev) };
            let mem_props = unsafe { instance.get_physical_device_memory_properties(pdev) };

            let name = props
                .device_name_as_c_str()
                .map(|c| c.to_string_lossy().into_owned())
                .unwrap_or_else(|_| "Unknown Vulkan Device".to_string());

            let device_type = match props.device_type {
                vk::PhysicalDeviceType::INTEGRATED_GPU => VulkanDeviceType::IntegratedGpu,
                vk::PhysicalDeviceType::DISCRETE_GPU => VulkanDeviceType::DiscreteGpu,
                vk::PhysicalDeviceType::CPU => VulkanDeviceType::Cpu,
                _ => VulkanDeviceType::Other,
            };

            let is_uma_apu = device_type == VulkanDeviceType::IntegratedGpu;
            let is_amd_radeon_780m = is_amd_radeon_780m_name(props.vendor_id, device_type, &name);

            let heap_count =
                (mem_props.memory_heap_count as usize).min(mem_props.memory_heaps.len());
            let total_device_local_bytes: u64 = mem_props.memory_heaps[..heap_count]
                .iter()
                .filter(|h| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL))
                .map(|h| h.size)
                .sum();

            let total_heap_mb = if total_device_local_bytes > 0 {
                Some(total_device_local_bytes / (1024 * 1024))
            } else {
                None
            };
            let available_heap_mb = if is_uma_apu {
                total_heap_mb.map(|h| h.min(available_ram_mb))
            } else {
                None
            };

            let major = vk::api_version_major(props.api_version);
            let minor = vk::api_version_minor(props.api_version);
            let patch = vk::api_version_patch(props.api_version);

            out.push(VulkanDeviceInfo {
                name,
                device_type,
                vendor_id: props.vendor_id,
                is_uma_apu,
                is_amd_radeon_780m,
                vulkan_api_version: format!("{major}.{minor}.{patch}"),
                total_heap_mb,
                available_heap_mb,
            });
        }
    }

    unsafe {
        instance.destroy_instance(None);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_budget_enforces_60_percent_and_4gb_os_headroom() {
        // 8 GiB system: 60% = 4915 MB, total - 4096 = 4096 MB => limit = 4096 MB
        let b8 = evaluate_memory_budget(
            8_192,
            6_000,
            520,
            2_800,
            512,
            Some(PerformancePreset::Balanced),
        );
        assert_eq!(b8.budget_limit_mb, 4_096);
        assert!(b8.fits_safely);

        // Over 4096 MB on 8 GiB must fail as Critical
        let b8_over = evaluate_memory_budget(
            8_192,
            6_000,
            1_400,
            5_500,
            512,
            Some(PerformancePreset::Balanced),
        );
        assert!(!b8_over.fits_safely);
        assert_eq!(b8_over.severity, BudgetSeverity::Critical);

        // 16 GiB system: 60% = 9830 MB, total - 4096 = 12288 MB => limit = 9830 MB
        let b16 = evaluate_memory_budget(
            16_384,
            12_000,
            1_400,
            5_500,
            1_024,
            Some(PerformancePreset::Balanced),
        );
        assert_eq!(b16.budget_limit_mb, 9_830);
        assert!(b16.fits_safely);
        assert_eq!(b16.severity, BudgetSeverity::Ok);

        // 32 GiB system: 60% = 19660 MB
        let b32 = evaluate_memory_budget(
            32_768,
            25_000,
            1_400,
            5_500,
            1_024,
            Some(PerformancePreset::Performance),
        );
        assert_eq!(b32.budget_limit_mb, 19_660);
        assert!(b32.fits_safely);
    }

    #[test]
    fn detects_amd_radeon_780m_uma_correctly() {
        assert!(is_amd_radeon_780m_name(
            0x1002,
            VulkanDeviceType::IntegratedGpu,
            "AMD Radeon(TM) 780M Graphics"
        ));
        assert!(!is_amd_radeon_780m_name(
            0x10DE,
            VulkanDeviceType::DiscreteGpu,
            "NVIDIA GeForce RTX 4070"
        ));
        assert!(!is_amd_radeon_780m_name(
            0x1002,
            VulkanDeviceType::DiscreteGpu,
            "AMD Radeon RX 780M Mock"
        ));

        let profile = build_hardware_profile(
            "AMD Ryzen 7 7840HS".into(),
            8,
            16,
            32_768,
            24_000,
            "Linux".into(),
            true,
            vec![VulkanDeviceInfo {
                name: "AMD Radeon 780M (RADV PHOENIX)".into(),
                device_type: VulkanDeviceType::IntegratedGpu,
                vendor_id: 0x1002,
                is_uma_apu: true,
                is_amd_radeon_780m: true,
                vulkan_api_version: "1.3.280".into(),
                total_heap_mb: Some(16_384),
                available_heap_mb: Some(16_384),
            }],
        );
        assert_eq!(profile.recommended_preset, PerformancePreset::Performance);
        assert!(profile.advisory_notes.iter().any(|n| n.contains("780M")));
    }

    #[test]
    fn detect_hardware_profile_never_panics_on_host_or_headless_ci() {
        let profile = detect_hardware_profile();
        assert!(profile.physical_cores >= 1);
        assert!(profile.logical_cores >= 1);
        assert!(profile.total_ram_mb > 0);
    }
}
