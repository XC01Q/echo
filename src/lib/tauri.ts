import { Channel, invoke } from '@tauri-apps/api/core';
import type {
  ApiKeyStatus,
  ApiKeyVerificationResult,
  AppSettings,
  AudioDeviceInfo,
  AudioProcessInfo,
  ConversationTurn,
  DiagnosticsSnapshot,
  DiscoveredModel,
  HardwareProfile,
  LiveEvent,
  LocalLlmEngineStatus,
  LocalLlmModelEntry,
  LocalSttModel,
  LocalSttSettings,
  LocalSttStatus,
  MemoryBudgetCheck,
  ModelDownloadProgress,
  ModelInfo,
  OfflineAiSettings,
  OverlaySettings,
  PerformancePreset,
  PricingTier,
  ProviderCapabilities,
  ProviderConfig,
  ProviderHealth,
  ProviderKind,
  ProviderSummary,
  ProviderUsageSnapshot,
  ScreenTarget,
  SessionRecord,
  UsageSnapshot,
  VadSettings,
  Workspace,
  WorkspaceDocument,
} from '../types/echo';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__);
}

// --- Preview / Test Fallback State (used only outside Tauri WebView) ---

export const DEFAULT_VAD_SETTINGS: VadSettings = {
  sensitivity: 0.6,
  speech_threshold: 0.015,
  silence_duration_ms: 700,
  pre_roll_ms: 300,
  post_roll_ms: 250,
  max_utterance_ms: 15000,
};

export const DEFAULT_LOCAL_STT_SETTINGS: LocalSttSettings = {
  backend: 'whisper_server',
  model_id: 'ggml-large-v3-turbo-q5_0',
  language: 'auto',
  threads: 4,
  use_gpu: false,
  server_url: 'http://127.0.0.1:8178',
  cli_path: null,
  models_dir: null,
  hybrid_send_images: false,
  question_debounce_ms: 900,
  context_window_turns: 12,
};

export const DEFAULT_OFFLINE_AI_SETTINGS: OfflineAiSettings = {
  strict_offline: true,
  performance_preset: 'balanced',
  models_dir: null,
  active_llm_model_id: null,
  gpu_layers: null,
  context_length: null,
  allow_lan_local_endpoints: false,
};

export const DEFAULT_SETTINGS: AppSettings = {
  onboarding_completed: false,
  billing_tier: 'free_only',
  live_model: 'gemini-3.8-live',
  text_model: 'gemini-3.8-flash',
  app_mode: 'auto_answer',
  answer_profile: 'short',
  response_language: { kind: 'auto' },
  ui_language: 'en',
  theme: 'dark',
  reduced_power_mode: false,
  custom_instructions: null,
  domain_topic: null,
  active_workspace_id: null,
  audio_mode: { kind: 'system_audio' },
  system_device_id: null,
  mic_device_id: null,
  overlay: {
    always_on_top: true,
    opacity: 0.94,
    font_size_px: 14,
    x: null,
    y: null,
    width: 420,
    height: 300,
    collapsed: false,
  },
  shortcuts: {
    toggle_listening: 'CommandOrControl+Shift+L',
    pause_resume: 'CommandOrControl+Shift+P',
    answer_now: 'CommandOrControl+Shift+Enter',
    toggle_overlay: 'CommandOrControl+Shift+O',
    capture_screenshot: 'CommandOrControl+Shift+S',
    clear_context: 'CommandOrControl+Shift+X',
  },
  screen_capture: {
    enabled: false,
    interval_secs: 5,
    jpeg_quality: 75,
    max_dimension_px: 1280,
    change_threshold: 0.04,
  },
  privacy: {
    save_raw_audio: false,
    save_transcripts: true,
    acknowledged_cloud_processing: false,
  },
  usage_limits: {
    max_session_minutes: 60,
    max_daily_requests: 500,
    max_estimated_usd: 1.0,
    stop_on_limit: true,
  },
  mute_model_audio_output: true,
  processing_mode: 'cloud',
  active_llm_provider_id: 'default-gemini',
  active_vision_provider_id: 'default-gemini',
  active_stt_engine: 'gemini_live',
  vad: { ...DEFAULT_VAD_SETTINGS },
  local_stt: { ...DEFAULT_LOCAL_STT_SETTINGS },
  offline_settings: { ...DEFAULT_OFFLINE_AI_SETTINGS },
};

const PREVIEW_MODELS: ModelInfo[] = [
  {
    id: 'gemini-3.8-live',
    display_name: 'Gemini 3.8 Live',
    supports_live_api: true,
    supports_native_audio: true,
    supports_text_endpoint: false,
    supports_vision: true,
    supports_thinking: false,
    free_tier_available: true,
    deprecated: false,
    notes: 'Flagship low-latency Live API model (AUDIO modality + server outputAudioTranscription).',
  },
  {
    id: 'gemini-3.8-live-extended-thinking',
    display_name: 'Gemini 3.8 Live (Extended Thinking)',
    supports_live_api: true,
    supports_native_audio: true,
    supports_text_endpoint: false,
    supports_vision: true,
    supports_thinking: true,
    free_tier_available: true,
    deprecated: false,
    notes: 'Background reasoning Live API variant; higher latency, deeper analysis.',
  },
  {
    id: 'gemini-3.8-flash',
    display_name: 'Gemini 3.8 Flash',
    supports_live_api: false,
    supports_native_audio: false,
    supports_text_endpoint: true,
    supports_vision: true,
    supports_thinking: true,
    free_tier_available: true,
    deprecated: false,
    notes: 'Fast companion REST model for Text Assistant and silent screen analysis.',
  },
  {
    id: 'gemini-3.5-flash-lite',
    display_name: 'Gemini 3.5 Flash Lite',
    supports_live_api: false,
    supports_native_audio: false,
    supports_text_endpoint: true,
    supports_vision: true,
    supports_thinking: false,
    free_tier_available: true,
    deprecated: false,
    notes: 'Lightweight REST text/multimodal model with generous Free Tier limits.',
  },
  {
    id: 'gemini-2.5-flash',
    display_name: 'Gemini 2.5 Flash',
    supports_live_api: false,
    supports_native_audio: false,
    supports_text_endpoint: true,
    supports_vision: true,
    supports_thinking: true,
    free_tier_available: true,
    deprecated: false,
    notes: 'Stable previous-generation REST multimodal model.',
  },
  {
    id: 'gemini-2.5-flash-native-audio-preview-12-2025',
    display_name: 'Gemini 2.5 Flash Native Audio (Legacy)',
    supports_live_api: true,
    supports_native_audio: true,
    supports_text_endpoint: false,
    supports_vision: true,
    supports_thinking: false,
    free_tier_available: false,
    deprecated: true,
    notes: 'Paid Tier only; blocked in Free Only mode. Scheduled shutdown 2027-03-31.',
  },
];

let previewSettings: AppSettings = structuredClone(DEFAULT_SETTINGS);
let previewApiKey: string | null = null;
let previewAudioTestTimer: ReturnType<typeof setInterval> | null = null;
let previewSessionTimer: ReturnType<typeof setInterval> | null = null;
let previewEventSink: ((ev: LiveEvent) => void) | null = null;
let previewUsage: UsageSnapshot = {
  billing_tier: 'free_only',
  sessions_count: 0,
  audio_seconds_sent: 0,
  image_frames_sent: 0,
  requests_count: 0,
  prompt_tokens: 0,
  response_tokens: 0,
  total_tokens: 0,
  estimated_cost_usd: 0,
  is_local_estimate: true,
  limit_warning: null,
};
let previewSessions: SessionRecord[] = [];
const previewTurns: Record<string, ConversationTurn[]> = {};
let previewWorkspaces: Workspace[] = [
  {
    id: 'ws-default',
    name: 'General Reference',
    description: 'Default workspace for quick documents',
    created_at: Date.now() - 86400_000,
    document_count: 0,
  },
];
let previewDocuments: WorkspaceDocument[] = [];

function maskKey(key: string): string {
  if (key.length <= 8) return '••••••••';
  return `${key.slice(0, 4)}••••••${key.slice(-4)}`;
}

export function isLocalProviderKind(kind: ProviderKind): boolean {
  return kind === 'ollama' || kind === 'lm_studio' || kind === 'llama_cpp_server';
}

export const isUpcomingLocalKind = isLocalProviderKind;

export function defaultBaseUrlForLocalKind(kind: ProviderKind): string {
  switch (kind) {
    case 'ollama':
      return 'http://127.0.0.1:11434';
    case 'lm_studio':
      return 'http://127.0.0.1:1234/v1';
    case 'llama_cpp_server':
      return 'http://127.0.0.1:9931';
    default:
      return 'http://127.0.0.1:11434';
  }
}

export function defaultPricingForKind(kind: ProviderKind): PricingTier {
  switch (kind) {
    case 'gemini':
    case 'open_router':
      return 'verified_free_tier';
    case 'ollama':
    case 'lm_studio':
    case 'llama_cpp_server':
      return 'local_free';
    case 'open_ai':
    case 'anthropic':
    case 'groq':
    case 'deep_seek':
      return 'potentially_paid';
    case 'open_ai_compatible':
    default:
      return 'unknown_pricing';
  }
}

export function isLoopbackUrl(rawUrl: string | null | undefined): boolean {
  if (!rawUrl) return false;
  try {
    const parsed = new URL(rawUrl.trim());
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return false;
    }
    if (parsed.username || parsed.password) {
      return false;
    }
    const host = parsed.hostname.replace(/\.$/, '').toLowerCase();
    return host === 'localhost' || host === '127.0.0.1' || host === '::1' || host === '[::1]';
  } catch {
    return false;
  }
}

export function getWhisperCliPlaceholder(platformHint?: string): string {
  const hint =
    platformHint ??
    (typeof navigator !== 'undefined'
      ? `${navigator.platform ?? ''} ${navigator.userAgent ?? ''}`
      : '');
  if (/windows|\bwin(32|64)\b/i.test(hint)) {
    return 'C:\\whisper\\whisper-cli.exe';
  }
  if (/macintosh|mac os|darwin|\bmac/i.test(hint)) {
    return '/opt/homebrew/bin/whisper-cli';
  }
  if (/linux|x11|wayland/i.test(hint)) {
    return '/usr/local/bin/whisper-cli';
  }
  return 'whisper-cli';
}

export function canUseLocalFreePricing(
  kind: ProviderKind,
  baseUrl: string | null | undefined
): boolean {
  if (isUpcomingLocalKind(kind)) return true;
  return kind === 'open_ai_compatible' && isLoopbackUrl(baseUrl);
}

export function defaultCapabilitiesForKind(kind: ProviderKind): ProviderCapabilities {
  switch (kind) {
    case 'gemini':
      return {
        native_audio: true,
        text_input: true,
        text_output: true,
        vision: true,
        streaming: true,
        function_calling: true,
        session_resumption: true,
        transcription: true,
        usage_accounting: true,
        local_inference: false,
        model_discovery: true,
        max_context_tokens: 1_048_576,
      };
    case 'open_ai':
    case 'anthropic':
    case 'open_router':
      return {
        native_audio: false,
        text_input: true,
        text_output: true,
        vision: true,
        streaming: true,
        function_calling: true,
        session_resumption: false,
        transcription: false,
        usage_accounting: true,
        local_inference: false,
        model_discovery: true,
        max_context_tokens: 128_000,
      };
    case 'groq':
    case 'deep_seek':
    case 'open_ai_compatible':
      return {
        native_audio: false,
        text_input: true,
        text_output: true,
        vision: false,
        streaming: true,
        function_calling: true,
        session_resumption: false,
        transcription: false,
        usage_accounting: true,
        local_inference: false,
        model_discovery: true,
        max_context_tokens: 128_000,
      };
    case 'ollama':
    case 'lm_studio':
    case 'llama_cpp_server':
      return {
        native_audio: false,
        text_input: true,
        text_output: true,
        vision: false,
        streaming: true,
        function_calling: false,
        session_resumption: false,
        transcription: false,
        usage_accounting: true,
        local_inference: true,
        model_discovery: true,
        max_context_tokens: 32_768,
      };
  }
}

export function isPaidPricingTier(tier: PricingTier): boolean {
  return tier === 'potentially_paid' || tier === 'unknown_pricing';
}

export function isProviderBlockedByFreeOnly(
  billingTier: AppSettings['billing_tier'],
  pricingTier: PricingTier
): boolean {
  return billingTier === 'free_only' && isPaidPricingTier(pricingTier);
}

export function canProviderUseVision(provider: ProviderSummary | null | undefined): boolean {
  return Boolean(provider?.capabilities.vision);
}

export function canProviderUseNativeAudio(provider: ProviderSummary | null | undefined): boolean {
  return Boolean(provider?.capabilities.native_audio);
}

function clampNumber(value: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, value));
}

export function clampVadSettings(vad: VadSettings): VadSettings {
  return {
    sensitivity: Number(clampNumber(vad.sensitivity, 0, 1, DEFAULT_VAD_SETTINGS.sensitivity).toFixed(2)),
    speech_threshold: Number(
      clampNumber(vad.speech_threshold, 0.001, 0.5, DEFAULT_VAD_SETTINGS.speech_threshold).toFixed(3)
    ),
    silence_duration_ms: Math.round(
      clampNumber(vad.silence_duration_ms, 150, 5000, DEFAULT_VAD_SETTINGS.silence_duration_ms)
    ),
    pre_roll_ms: Math.round(clampNumber(vad.pre_roll_ms, 0, 2000, DEFAULT_VAD_SETTINGS.pre_roll_ms)),
    post_roll_ms: Math.round(clampNumber(vad.post_roll_ms, 0, 2000, DEFAULT_VAD_SETTINGS.post_roll_ms)),
    max_utterance_ms: Math.round(
      clampNumber(vad.max_utterance_ms, 2000, 120000, DEFAULT_VAD_SETTINGS.max_utterance_ms)
    ),
  };
}

function hasValidLocalSttConfig(settings: AppSettings): boolean {
  if (!settings.local_stt.model_id.trim()) return false;
  if (settings.local_stt.backend === 'whisper_server') {
    return isLoopbackUrl(settings.local_stt.server_url);
  }
  if (settings.local_stt.backend === 'whisper_cli') {
    return Boolean(settings.local_stt.cli_path?.trim());
  }
  return true;
}

export function canStartHybridSession(settings: AppSettings): boolean {
  if (settings.processing_mode !== 'hybrid') return false;
  if (!settings.active_llm_provider_id) return false;
  return hasValidLocalSttConfig(settings);
}

export function canStartOfflineSession(
  settings: AppSettings,
  providers: ProviderSummary[]
): boolean {
  if (settings.processing_mode !== 'offline') return false;
  if (!hasValidLocalSttConfig(settings)) return false;
  const activeProvider = providers.find(
    (p) => p.config.id === settings.active_llm_provider_id && p.config.enabled
  );
  if (!activeProvider || !isLocalProviderKind(activeProvider.config.kind)) {
    return false;
  }
  if (settings.offline_settings.strict_offline) {
    const endpoint =
      activeProvider.config.base_url?.trim() ||
      defaultBaseUrlForLocalKind(activeProvider.config.kind);
    return isLoopbackUrl(endpoint);
  }
  return true;
}

export function canSendImagesInCurrentMode(
  settings: Pick<AppSettings, 'processing_mode' | 'local_stt'>,
  capsOrProvider?: ProviderCapabilities | ProviderSummary | null
): boolean {
  if (settings.processing_mode === 'offline') return false;
  if (settings.processing_mode === 'hybrid' && !settings.local_stt.hybrid_send_images) {
    return false;
  }
  if (!capsOrProvider) return false;
  const caps = 'capabilities' in capsOrProvider ? capsOrProvider.capabilities : capsOrProvider;
  return Boolean(caps.vision);
}

const PREVIEW_STT_MODELS_CATALOG: LocalSttModel[] = [
  {
    id: 'ggml-tiny-q5_1',
    filename: 'ggml-tiny-q5_1.bin',
    display_name: 'Whisper Tiny (Q5_1)',
    size_bytes: 32_152_673,
    ram_required_mb: 125,
    languages: ['auto', 'en', 'uk', 'ru'],
    license: 'MIT',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin',
    sha256: '818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7',
  },
  {
    id: 'ggml-base-q5_1',
    filename: 'ggml-base-q5_1.bin',
    display_name: 'Whisper Base (Q5_1)',
    size_bytes: 59_707_625,
    ram_required_mb: 210,
    languages: ['auto', 'en', 'uk', 'ru'],
    license: 'MIT',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin',
    sha256: '422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898',
  },
  {
    id: 'ggml-small-q5_1',
    filename: 'ggml-small-q5_1.bin',
    display_name: 'Whisper Small (Q5_1)',
    size_bytes: 190_085_487,
    ram_required_mb: 520,
    languages: ['auto', 'en', 'uk', 'ru'],
    license: 'MIT',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin',
    sha256: 'ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb',
  },
  {
    id: 'ggml-medium-q5_0',
    filename: 'ggml-medium-q5_0.bin',
    display_name: 'Whisper Medium (Q5_0)',
    size_bytes: 539_212_467,
    ram_required_mb: 1300,
    languages: ['auto', 'en', 'uk', 'ru'],
    license: 'MIT',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium-q5_0.bin',
    sha256: '19fea4b380c3a618ec4723c3eef2eb785ffba0d0538cf43f8f235e7b3b34220f',
  },
  {
    id: 'ggml-large-v3-turbo-q5_0',
    filename: 'ggml-large-v3-turbo-q5_0.bin',
    display_name: 'Whisper Large v3 Turbo (Q5_0)',
    size_bytes: 574_041_195,
    ram_required_mb: 1400,
    languages: ['auto', 'en', 'uk', 'ru'],
    license: 'MIT',
    recommended: true,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin',
    sha256: '394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2',
  },
  {
    id: 'ggml-large-v3-turbo-q8_0',
    filename: 'ggml-large-v3-turbo-q8_0.bin',
    display_name: 'Whisper Large v3 Turbo (Q8_0)',
    size_bytes: 874_188_075,
    ram_required_mb: 1900,
    languages: ['auto', 'en', 'uk', 'ru'],
    license: 'MIT',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q8_0.bin',
    sha256: '317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1',
  },
  {
    id: 'ggml-large-v3-q5_0',
    filename: 'ggml-large-v3-q5_0.bin',
    display_name: 'Whisper Large v3 (Q5_0)',
    size_bytes: 1_081_140_203,
    ram_required_mb: 2200,
    languages: ['auto', 'en', 'uk', 'ru'],
    license: 'MIT',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-q5_0.bin',
    sha256: 'd75795ecff3f83b5faa89d1900604ad8c780abd5739fae406de19f23ecd98ad1',
  },
];

let previewSttModels: LocalSttModel[] = structuredClone(PREVIEW_STT_MODELS_CATALOG);
const previewDownloadCancelled = new Set<string>();

const PREVIEW_LLM_MODELS_CATALOG: LocalLlmModelEntry[] = [
  {
    id: 'qwen2.5-3b-instruct-q4_k_m',
    filename: 'qwen2.5-3b-instruct-q4_k_m.gguf',
    display_name: 'Qwen 2.5 3B Instruct (Q4_K_M — Fast)',
    quantization: 'Q4_K_M',
    parameter_size: '3B',
    size_bytes: 2_104_860_000,
    ram_required_mb: 3_100,
    license: 'Apache-2.0',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url:
      'https://huggingface.co/Qwen/Qwen2.5-3B-Instruct-GGUF/resolve/main/qwen2.5-3b-instruct-q4_k_m.gguf',
    sha256: null,
    source: 'catalog',
  },
  {
    id: 'qwen2.5-7b-instruct-q4_k_m',
    filename: 'qwen2.5-7b-instruct-q4_k_m.gguf',
    display_name: 'Qwen 2.5 7B Instruct (Q4_K_M — Recommended)',
    quantization: 'Q4_K_M',
    parameter_size: '7B',
    size_bytes: 4_683_070_000,
    ram_required_mb: 5_800,
    license: 'Apache-2.0',
    recommended: true,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url:
      'https://huggingface.co/Qwen/Qwen2.5-7B-Instruct-GGUF/resolve/main/qwen2.5-7b-instruct-q4_k_m.gguf',
    sha256: null,
    source: 'catalog',
  },
  {
    id: 'llama-3.2-3b-instruct-q4_k_m',
    filename: 'Llama-3.2-3B-Instruct-Q4_K_M.gguf',
    display_name: 'Llama 3.2 3B Instruct (Q4_K_M)',
    quantization: 'Q4_K_M',
    parameter_size: '3B',
    size_bytes: 2_019_370_000,
    ram_required_mb: 3_000,
    license: 'Llama-3.2 Community License',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url:
      'https://huggingface.co/bartowski/Llama-3.2-3B-Instruct-GGUF/resolve/main/Llama-3.2-3B-Instruct-Q4_K_M.gguf',
    sha256: null,
    source: 'catalog',
  },
  {
    id: 'mistral-7b-instruct-v0.3-q4_k_m',
    filename: 'Mistral-7B-Instruct-v0.3-Q4_K_M.gguf',
    display_name: 'Mistral 7B Instruct v0.3 (Q4_K_M)',
    quantization: 'Q4_K_M',
    parameter_size: '7B',
    size_bytes: 4_372_810_000,
    ram_required_mb: 5_500,
    license: 'Apache-2.0',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url:
      'https://huggingface.co/bartowski/Mistral-7B-Instruct-v0.3-GGUF/resolve/main/Mistral-7B-Instruct-v0.3-Q4_K_M.gguf',
    sha256: null,
    source: 'catalog',
  },
];

let previewLlmModels: LocalLlmModelEntry[] = structuredClone(PREVIEW_LLM_MODELS_CATALOG);
const previewLlmDownloadCancelled = new Set<string>();

async function runPreviewDownload<T extends { id: string; size_bytes: number }>(
  modelId: string,
  catalog: T[],
  cancelledSet: Set<string>,
  onProgress: (progress: ModelDownloadProgress) => void,
  onComplete: (model: T, idx: number) => T
): Promise<T> {
  cancelledSet.delete(modelId);
  const idx = catalog.findIndex((m) => m.id === modelId);
  if (idx < 0) {
    throw new Error(`Unknown model "${modelId}".`);
  }
  const model = catalog[idx];
  const total = model.size_bytes;
  const steps = 4;
  for (let step = 1; step <= steps; step++) {
    if (cancelledSet.has(modelId)) {
      onProgress({
        model_id: modelId,
        downloaded_bytes: Math.round((total * (step - 1)) / steps),
        total_bytes: total,
        status: 'cancelled',
        error: null,
      });
      throw new Error(`Download cancelled for "${modelId}".`);
    }
    onProgress({
      model_id: modelId,
      downloaded_bytes: Math.round((total * step) / steps),
      total_bytes: total,
      status: step === steps ? 'completed' : 'downloading',
      error: null,
    });
    if (step < steps) {
      await new Promise((resolve) => setTimeout(resolve, 15));
    }
  }
  return structuredClone(onComplete(model, idx));
}

let previewProviders: ProviderConfig[] = [
  {
    id: 'default-gemini',
    name: 'Google Gemini (Default)',
    kind: 'gemini',
    enabled: true,
    base_url: null,
    default_model: 'gemini-3.8-flash',
    live_model: 'gemini-3.8-live',
    pricing_tier: 'verified_free_tier',
    paid_consent_acknowledged: false,
    timeout_secs: 30,
    temperature: 0.4,
    max_output_tokens: 2048,
    secret_key_id: 'gemini_api_key',
  },
];

const previewProviderSecrets: Record<string, string> = {};

function toProviderSummary(config: ProviderConfig): ProviderSummary {
  const secret =
    config.id === 'default-gemini'
      ? previewProviderSecrets[config.secret_key_id] ?? previewApiKey
      : previewProviderSecrets[config.secret_key_id] ?? null;
  return {
    config: structuredClone(config),
    capabilities: defaultCapabilitiesForKind(config.kind),
    has_secret: Boolean(secret),
    secret_masked: secret ? maskKey(secret) : null,
  };
}

let previewProviderUsage: ProviderUsageSnapshot[] = [
  {
    provider_id: 'default-gemini',
    requests_count: 0,
    prompt_tokens: 0,
    response_tokens: 0,
    total_tokens: 0,
    estimated_cost_usd: 0,
    is_local_estimate: true,
    halted_429: false,
  },
];

async function call<T>(cmd: string, args?: Record<string, unknown>, fallback?: () => T | Promise<T>): Promise<T> {
  if (isTauriRuntime()) {
    return invoke<T>(cmd, args);
  }
  if (fallback) {
    return fallback();
  }
  throw new Error(`Tauri command "${cmd}" unavailable in browser preview.`);
}

export const echoApi = {
  // Settings
  getSettings: () => call<AppSettings>('get_settings', undefined, () => structuredClone(previewSettings)),
  updateSettings: (settings: AppSettings) =>
    call<AppSettings>('update_settings', { settings }, () => {
      previewSettings = structuredClone(settings);
      previewUsage.billing_tier = settings.billing_tier;
      return structuredClone(previewSettings);
    }),

  // API Key (never returns raw key)
  getApiKeyStatus: () =>
    call<ApiKeyStatus>('get_api_key_status', undefined, () => ({
      configured: Boolean(previewApiKey),
      masked: previewApiKey ? maskKey(previewApiKey) : null,
    })),
  saveApiKey: (apiKey: string) =>
    call<ApiKeyStatus>('save_api_key', { apiKey }, () => {
      previewApiKey = apiKey.trim();
      return {
        configured: Boolean(previewApiKey),
        masked: previewApiKey ? maskKey(previewApiKey) : null,
      };
    }),
  deleteApiKey: () =>
    call<ApiKeyStatus>('delete_api_key', undefined, () => {
      previewApiKey = null;
      return { configured: false, masked: null };
    }),
  verifyApiKey: (apiKey?: string) =>
    call<ApiKeyVerificationResult>('verify_api_key', apiKey ? { apiKey } : undefined, () => {
      const target = (apiKey ?? previewApiKey ?? '').trim();
      if (!target || target.length < 12) {
        return { valid: false, message: 'Preview mode: enter a valid API key (>= 12 chars).' };
      }
      return { valid: true, message: 'Preview mode: key format accepted.', latency_ms: 42 };
    }),

  // Audio Devices & Test
  listAudioDevices: () =>
    call<AudioDeviceInfo[]>('list_audio_devices', undefined, () => [
      {
        id: 'default-loopback',
        name: 'System Default Output (Loopback)',
        kind: 'render_loopback',
        is_default: true,
        is_bluetooth_hfp: false,
        is_usb_interface: false,
        sample_rate: 48000,
        channels: 2,
      },
      {
        id: 'default-mic',
        name: 'Default Microphone',
        kind: 'microphone',
        is_default: true,
        is_bluetooth_hfp: false,
        is_usb_interface: false,
        sample_rate: 48000,
        channels: 1,
      },
    ]),
  listAudioProcesses: () =>
    call<AudioProcessInfo[]>('list_audio_processes', undefined, () => [
      { pid: 1024, name: 'chrome.exe' },
      { pid: 2048, name: 'zoom.exe' },
    ]),
  startAudioTest: (onEvent: (event: LiveEvent) => void) => {
    if (isTauriRuntime()) {
      const channel = new Channel<LiveEvent>();
      channel.onmessage = onEvent;
      return invoke<void>('start_audio_test', { onEvent: channel });
    }
    if (previewAudioTestTimer) clearInterval(previewAudioTestTimer);
    let phase = 0;
    previewAudioTestTimer = setInterval(() => {
      phase += 0.35;
      const rms = Math.max(0.02, Math.min(0.65, 0.18 + Math.sin(phase) * 0.14));
      onEvent({ type: 'audio_level', rms, peak: Math.min(0.95, rms * 1.45), active: rms > 0.05 });
    }, 40);
    return Promise.resolve();
  },
  stopAudioTest: () =>
    call<void>('stop_audio_test', undefined, () => {
      if (previewAudioTestTimer) {
        clearInterval(previewAudioTestTimer);
        previewAudioTestTimer = null;
      }
    }),

  // Live Session
  startLiveSession: (onEvent: (event: LiveEvent) => void) => {
    if (isTauriRuntime()) {
      const channel = new Channel<LiveEvent>();
      channel.onmessage = onEvent;
      return invoke<void>('start_live_session', { onEvent: channel });
    }
    previewEventSink = onEvent;
    onEvent({ type: 'state_changed', state: 'connecting', detail: 'Preview mode' });
    setTimeout(() => {
      onEvent({ type: 'state_changed', state: 'listening', detail: 'Preview mode active' });
    }, 200);
    if (previewSessionTimer) clearInterval(previewSessionTimer);
    let t = 0;
    previewSessionTimer = setInterval(() => {
      t += 0.25;
      const rms = Math.max(0.01, 0.12 + Math.sin(t) * 0.08);
      onEvent({ type: 'audio_level', rms, peak: rms * 1.3, active: rms > 0.06 });
    }, 40);
    previewUsage = { ...previewUsage, sessions_count: previewUsage.sessions_count + 1 };
    const id = `sess-${Date.now()}`;
    previewSessions = [
      {
        id,
        title:
          previewSettings.processing_mode === 'offline'
            ? 'Preview Offline Session'
            : previewSettings.processing_mode === 'hybrid'
              ? 'Preview Hybrid Session'
              : 'Preview Live Session',
        mode: previewSettings.app_mode,
        model_id:
          previewSettings.processing_mode === 'offline'
            ? previewSettings.offline_settings.active_llm_model_id ?? 'local-offline-llm'
            : previewSettings.live_model,
        workspace_id: previewSettings.active_workspace_id,
        started_at: Math.floor(Date.now() / 1000),
        ended_at: null,
        duration_secs: 0,
        total_tokens: 0,
      },
      ...previewSessions,
    ];
    return Promise.resolve();
  },
  pauseSession: () =>
    call<void>('pause_session', undefined, () => {
      previewEventSink?.({ type: 'state_changed', state: 'paused', detail: null });
    }),
  resumeSession: () =>
    call<void>('resume_session', undefined, () => {
      previewEventSink?.({ type: 'state_changed', state: 'listening', detail: null });
    }),
  stopSession: () =>
    call<void>('stop_session', undefined, () => {
      if (previewSessionTimer) {
        clearInterval(previewSessionTimer);
        previewSessionTimer = null;
      }
      previewEventSink?.({ type: 'state_changed', state: 'stopped', detail: null });
      previewEventSink = null;
    }),
  answerNow: () =>
    call<void>('answer_now', undefined, () => {
      const turnId = `turn-${Date.now()}`;
      previewEventSink?.({ type: 'state_changed', state: 'responding', detail: null });
      previewEventSink?.({
        type: 'output_turn_complete',
        turn_id: turnId,
        full_text:
          'Preview response (connect Tauri backend for live Gemini streaming).\n\nInline formula example: $E = mc^2$.',
      });
      previewEventSink?.({ type: 'state_changed', state: 'listening', detail: null });
    }),
  sendTextQuery: (query: string) =>
    call<void>('send_text_query', { query }, () => {
      const turnId = `turn-${Date.now()}`;
      previewEventSink?.({ type: 'question_detected', turn_id: turnId, question: query });
      previewEventSink?.({
        type: 'output_turn_complete',
        turn_id: turnId,
        full_text: `Preview reply to: **${query}**\n\nRun inside Tauri desktop runtime for live Gemini responses.`,
      });
      previewUsage = {
        ...previewUsage,
        requests_count: previewUsage.requests_count + 1,
        prompt_tokens: previewUsage.prompt_tokens + 24,
        response_tokens: previewUsage.response_tokens + 36,
        total_tokens: previewUsage.total_tokens + 60,
      };
      previewEventSink?.({ type: 'usage_update', snapshot: { ...previewUsage } });
    }),
  clearContext: () => call<void>('clear_context', undefined, () => undefined),

  // Models & Usage
  listModels: () => call<ModelInfo[]>('list_models', undefined, () => PREVIEW_MODELS),
  getUsageSnapshot: () => call<UsageSnapshot>('get_usage_snapshot', undefined, () => ({ ...previewUsage })),
  resetDailyUsage: () =>
    call<UsageSnapshot>('reset_daily_usage', undefined, () => {
      previewUsage = {
        ...previewUsage,
        sessions_count: 0,
        audio_seconds_sent: 0,
        image_frames_sent: 0,
        requests_count: 0,
        prompt_tokens: 0,
        response_tokens: 0,
        total_tokens: 0,
        estimated_cost_usd: 0,
        limit_warning: null,
      };
      return { ...previewUsage };
    }),

  // History
  listSessions: () => call<SessionRecord[]>('list_sessions', undefined, () => [...previewSessions]),
  getSessionTurns: (sessionId: string) =>
    call<ConversationTurn[]>('get_session_turns', { sessionId }, () => previewTurns[sessionId] ?? []),
  deleteSession: (sessionId: string) =>
    call<void>('delete_session', { sessionId }, () => {
      previewSessions = previewSessions.filter((s) => s.id !== sessionId);
      delete previewTurns[sessionId];
    }),
  exportSessionMarkdown: (sessionId: string) =>
    call<string>('export_session_markdown', { sessionId }, () => {
      const s = previewSessions.find((item) => item.id === sessionId);
      const turns = previewTurns[sessionId] ?? [];
      const header = `# ${s?.title ?? 'Echo AI Session'}\n\n- Model: ${s?.model_id ?? 'unknown'}\n- Mode: ${s?.mode ?? 'unknown'}\n\n`;
      return header + turns.map((t) => `### ${t.role}\n\n${t.content}\n`).join('\n');
    }),

  // Knowledge Base
  listWorkspaces: () => call<Workspace[]>('list_workspaces', undefined, () => [...previewWorkspaces]),
  createWorkspace: (name: string, description?: string) =>
    call<Workspace>('create_workspace', { name, description: description ?? null }, () => {
      const ws: Workspace = {
        id: `ws-${Date.now()}`,
        name,
        description: description ?? null,
        created_at: Math.floor(Date.now() / 1000),
        document_count: 0,
      };
      previewWorkspaces = [ws, ...previewWorkspaces];
      return ws;
    }),
  deleteWorkspace: (workspaceId: string) =>
    call<void>('delete_workspace', { workspaceId }, () => {
      previewWorkspaces = previewWorkspaces.filter((w) => w.id !== workspaceId);
      previewDocuments = previewDocuments.filter((d) => d.workspace_id !== workspaceId);
    }),
  listDocuments: (workspaceId: string) =>
    call<WorkspaceDocument[]>('list_documents', { workspaceId }, () =>
      previewDocuments.filter((d) => d.workspace_id === workspaceId)
    ),
  uploadDocument: (params: {
    workspaceId: string;
    filename: string;
    mimeType: string;
    bytes: number[];
  }) => {
    const MAX_UPLOAD_BYTES = 16 * 1024 * 1024;
    if (params.bytes.length > MAX_UPLOAD_BYTES) {
      return Promise.reject(
        new Error(`File "${params.filename}" exceeds the 16 MiB upload limit.`)
      );
    }
    return call<WorkspaceDocument>('upload_document', params, () => {
      const doc: WorkspaceDocument = {
        id: `doc-${Date.now()}`,
        workspace_id: params.workspaceId,
        filename: params.filename,
        mime_type: params.mimeType,
        size_bytes: params.bytes.length,
        files_api_uri: null,
        status: 'local_only (preview)',
        created_at: Math.floor(Date.now() / 1000),
      };
      previewDocuments = [doc, ...previewDocuments];
      return doc;
    });
  },
  deleteDocument: (documentId: string) =>
    call<void>('delete_document', { documentId }, () => {
      previewDocuments = previewDocuments.filter((d) => d.id !== documentId);
    }),

  // Screen Capture
  listScreenTargets: () =>
    call<ScreenTarget[]>('list_screen_targets', undefined, () => [
      { id: 'display-1', name: 'Primary Display', kind: 'display', width: 1920, height: 1080 },
    ]),
  captureScreenNow: (targetId?: string) =>
    call<{ width: number; height: number; bytes_len: number }>(
      'capture_screen_now',
      targetId ? { targetId } : undefined,
      () => ({ width: 1280, height: 720, bytes_len: 48210 })
    ),

  // Diagnostics
  getDiagnostics: () =>
    call<DiagnosticsSnapshot>('get_diagnostics', undefined, () => ({
      components: [
        { name: 'Audio Engine', status: 'idle', detail: 'Preview mode (browser)' },
        { name: 'Gemini Live WS', status: 'idle', detail: 'Standby' },
        { name: 'SQLite Storage', status: 'ok', detail: 'In-memory preview' },
        { name: 'OS Keyring', status: previewApiKey ? 'ok' : 'idle', detail: previewApiKey ? 'Configured' : 'Not set' },
      ],
      capture_latency_ms: null,
      ws_rtt_ms: null,
      first_token_ms: null,
      dropped_audio_frames: 0,
      logs: [],
      platform: typeof navigator !== 'undefined' ? navigator.platform : 'unknown',
      app_version: '0.1.0',
    })),
  exportDiagnostics: () =>
    call<string>('export_diagnostics', undefined, async () => {
      const snap = await echoApi.getDiagnostics();
      return JSON.stringify(snap, null, 2);
    }),
  runConnectionTest: () =>
    call<{ ok: boolean; latency_ms: number; message: string }>('run_connection_test', undefined, () => ({
      ok: Boolean(previewApiKey),
      latency_ms: 38,
      message: previewApiKey ? 'Preview connection test passed.' : 'No API key configured.',
    })),

  // Overlay
  toggleOverlay: () => call<boolean>('toggle_overlay', undefined, () => true),
  updateOverlaySettings: (overlay: OverlaySettings) =>
    call<OverlaySettings>('update_overlay_settings', { overlay }, () => {
      previewSettings.overlay = overlay;
      return overlay;
    }),

  // AI Providers (v0.2.0)
  listProviders: () =>
    call<ProviderSummary[]>('list_providers', undefined, () =>
      previewProviders.map(toProviderSummary)
    ),
  saveProvider: (config: ProviderConfig, apiKey?: string | null) =>
    call<ProviderSummary>('save_provider', { config, apiKey: apiKey ?? null }, () => {
      const normalized: ProviderConfig = {
        ...config,
        secret_key_id: config.secret_key_id || `provider_${config.id}`,
      };
      if (apiKey && apiKey.trim()) {
        previewProviderSecrets[normalized.secret_key_id] = apiKey.trim();
        if (normalized.id === 'default-gemini') {
          previewApiKey = apiKey.trim();
        }
      }
      const idx = previewProviders.findIndex((p) => p.id === normalized.id);
      if (idx >= 0) {
        previewProviders[idx] = normalized;
      } else {
        previewProviders = [...previewProviders, normalized];
      }
      if (!previewProviderUsage.some((u) => u.provider_id === normalized.id)) {
        previewProviderUsage = [
          ...previewProviderUsage,
          {
            provider_id: normalized.id,
            requests_count: 0,
            prompt_tokens: 0,
            response_tokens: 0,
            total_tokens: 0,
            estimated_cost_usd: 0,
            is_local_estimate: true,
            halted_429: false,
          },
        ];
      }
      return toProviderSummary(normalized);
    }),
  deleteProvider: (providerId: string) =>
    call<void>('delete_provider', { providerId }, () => {
      if (providerId === 'default-gemini') {
        throw new Error('Cannot delete the built-in default-gemini provider.');
      }
      const existing = previewProviders.find((p) => p.id === providerId);
      if (existing) {
        delete previewProviderSecrets[existing.secret_key_id];
      }
      previewProviders = previewProviders.filter((p) => p.id !== providerId);
    }),
  setProviderEnabled: (providerId: string, enabled: boolean) =>
    call<ProviderSummary>('set_provider_enabled', { providerId, enabled }, () => {
      const idx = previewProviders.findIndex((p) => p.id === providerId);
      if (idx < 0) {
        throw new Error(`Provider "${providerId}" not found.`);
      }
      previewProviders[idx] = { ...previewProviders[idx], enabled };
      return toProviderSummary(previewProviders[idx]);
    }),
  testProviderConnection: (providerId: string, apiKey?: string | null) =>
    call<ProviderHealth>(
      'test_provider_connection',
      { providerId, apiKey: apiKey ?? null },
      () => {
        const provider = previewProviders.find((p) => p.id === providerId);
        if (!provider) {
          return {
            provider_id: providerId,
            status: 'unknown',
            latency_ms: null,
            message: 'Provider not found.',
            checked_at: Math.floor(Date.now() / 1000),
          };
        }
        if (!provider.enabled) {
          return {
            provider_id: providerId,
            status: 'disabled',
            latency_ms: null,
            message: 'Provider is disabled.',
            checked_at: Math.floor(Date.now() / 1000),
          };
        }
        const secret =
          (apiKey && apiKey.trim()) ||
          (providerId === 'default-gemini' ? previewApiKey : null) ||
          previewProviderSecrets[provider.secret_key_id];
        if (!isUpcomingLocalKind(provider.kind) && !secret) {
          return {
            provider_id: providerId,
            status: 'unhealthy',
            latency_ms: null,
            message: 'Preview mode: no API key configured for this provider.',
            checked_at: Math.floor(Date.now() / 1000),
          };
        }
        return {
          provider_id: providerId,
          status: 'healthy',
          latency_ms: 48,
          message: `Preview mode: ${provider.name} connection verified.`,
          checked_at: Math.floor(Date.now() / 1000),
        };
      }
    ),
  discoverProviderModels: (providerId: string) =>
    call<DiscoveredModel[]>('discover_provider_models', { providerId }, () => {
      const provider = previewProviders.find((p) => p.id === providerId);
      if (!provider) return [];
      const caps = defaultCapabilitiesForKind(provider.kind);
      if (provider.kind === 'gemini') {
        return PREVIEW_MODELS.map((m) => ({
          id: m.id,
          display_name: m.display_name,
          provider_id: providerId,
          capabilities: {
            ...caps,
            native_audio: m.supports_native_audio,
            vision: m.supports_vision,
          },
          pricing_tier: m.free_tier_available ? 'verified_free_tier' : 'potentially_paid',
          deprecated: m.deprecated,
          notes: m.notes,
        }));
      }
      return [
        {
          id: provider.default_model,
          display_name: provider.default_model,
          provider_id: providerId,
          capabilities: caps,
          pricing_tier: provider.pricing_tier,
          deprecated: false,
          notes: `Preview discovered model for ${provider.kind}`,
        },
      ];
    }),
  getProviderUsage: () =>
    call<ProviderUsageSnapshot[]>('get_provider_usage', undefined, () =>
      structuredClone(previewProviderUsage)
    ),

  // Local STT Models & Hybrid Diagnostics (v0.3.0)
  listSttModels: () =>
    call<LocalSttModel[]>('list_stt_models', undefined, () =>
      structuredClone(previewSttModels)
    ),
  downloadSttModel: async (
    modelId: string,
    onProgress: (progress: ModelDownloadProgress) => void
  ): Promise<LocalSttModel> => {
    if (isTauriRuntime()) {
      const channel = new Channel<ModelDownloadProgress>();
      channel.onmessage = onProgress;
      return invoke<LocalSttModel>('download_stt_model', { modelId, onProgress: channel });
    }
    return runPreviewDownload(
      modelId,
      previewSttModels,
      previewDownloadCancelled,
      onProgress,
      (model, idx) => {
        const updated: LocalSttModel = {
          ...model,
          installed: true,
          installed_path: `preview://models/${model.filename}`,
          installed_bytes: model.size_bytes,
        };
        previewSttModels[idx] = updated;
        return updated;
      }
    );
  },
  cancelModelDownload: (modelId: string) =>
    call<void>('cancel_model_download', { modelId }, () => {
      previewDownloadCancelled.add(modelId);
    }),
  deleteSttModel: (modelId: string) =>
    call<void>('delete_stt_model', { modelId }, () => {
      const idx = previewSttModels.findIndex((m) => m.id === modelId);
      if (idx >= 0) {
        previewSttModels[idx] = {
          ...previewSttModels[idx],
          installed: false,
          installed_path: null,
          installed_bytes: null,
        };
      }
    }),
  importLocalSttModel: (sourcePath: string) =>
    call<LocalSttModel>('import_local_stt_model', { sourcePath }, () => {
      const trimmed = sourcePath.trim();
      if (!trimmed || !trimmed.toLowerCase().endsWith('.bin')) {
        throw new Error('Please select a valid GGML .bin model file.');
      }
      const filename = trimmed.split(/[\\/]/).pop() || 'custom-whisper.bin';
      const id = filename.replace(/\.bin$/i, '');
      const imported: LocalSttModel = {
        id,
        filename,
        display_name: `Imported (${filename})`,
        size_bytes: 150_000_000,
        ram_required_mb: 800,
        languages: ['auto', 'en', 'uk', 'ru'],
        license: 'MIT',
        recommended: false,
        installed: true,
        installed_path: trimmed,
        installed_bytes: 150_000_000,
        download_url: '',
        sha256: '',
      };
      const existingIdx = previewSttModels.findIndex((m) => m.id === id);
      if (existingIdx >= 0) {
        previewSttModels[existingIdx] = imported;
      } else {
        previewSttModels = [...previewSttModels, imported];
      }
      return structuredClone(imported);
    }),
  testLocalStt: () =>
    call<LocalSttStatus>('test_local_stt', undefined, () => {
      const cfg = previewSettings.local_stt;
      if (cfg.backend === 'whisper_server') {
        if (!isLoopbackUrl(cfg.server_url)) {
          return {
            ok: false,
            backend: cfg.backend,
            message: 'Whisper server URL must be a loopback address (127.0.0.1 / localhost).',
            latency_ms: null,
          };
        }
        return {
          ok: true,
          backend: cfg.backend,
          message: `Preview mode: Whisper server reachable at ${cfg.server_url}.`,
          latency_ms: 24,
        };
      }
      if (cfg.backend === 'whisper_cli') {
        if (!cfg.cli_path?.trim()) {
          return {
            ok: false,
            backend: cfg.backend,
            message: 'Specify the path to whisper-cli executable.',
            latency_ms: null,
          };
        }
        return {
          ok: true,
          backend: cfg.backend,
          message: `Preview mode: whisper-cli ready at ${cfg.cli_path}.`,
          latency_ms: 35,
        };
      }
      return {
        ok: true,
        backend: cfg.backend,
        message: 'Preview mode: In-process Whisper backend selected.',
        latency_ms: 18,
      };
    }),

  // Offline AI, Local LLM Engines & Hardware Profiling (v0.4.0)
  detectLocalLlmEngines: () =>
    call<LocalLlmEngineStatus[]>('detect_local_llm_engines', undefined, () => [
      {
        kind: 'ollama',
        name: 'Ollama',
        base_url: 'http://127.0.0.1:11434',
        reachable: true,
        loading: false,
        status_message: 'Preview mode: Ollama detected with 2 local models.',
        models: ['qwen2.5:7b-instruct-q4_K_M', 'llama3.2:3b'],
        latency_ms: 12,
      },
      {
        kind: 'lm_studio',
        name: 'LM Studio',
        base_url: 'http://127.0.0.1:1234/v1',
        reachable: false,
        loading: false,
        status_message: 'Preview mode: LM Studio server not running on 127.0.0.1:1234.',
        models: [],
        latency_ms: null,
      },
      {
        kind: 'llama_cpp_server',
        name: 'llama.cpp Server',
        base_url: 'http://127.0.0.1:9931',
        reachable: false,
        loading: false,
        status_message: 'Preview mode: llama-server not running on 127.0.0.1:9931.',
        models: [],
        latency_ms: null,
      },
    ]),
  getHardwareProfile: () =>
    call<HardwareProfile>('get_hardware_profile', undefined, () => ({
      cpu_brand: 'AMD Ryzen 7 7840HS (Preview)',
      physical_cores: 8,
      logical_cores: 16,
      total_ram_mb: 32_768,
      available_ram_mb: 22_528,
      os_name: typeof navigator !== 'undefined' ? navigator.platform || 'Unknown OS' : 'Preview OS',
      vulkan_available: true,
      vulkan_devices: [
        {
          name: 'AMD Radeon 780M Graphics (Preview)',
          device_type: 'integrated_gpu',
          vendor_id: 0x1002,
          is_uma_apu: true,
          is_amd_radeon_780m: true,
          vulkan_api_version: '1.3.275',
          total_heap_mb: 16_384,
          available_heap_mb: 14_336,
        },
      ],
      recommended_preset: 'balanced',
      recommended_whisper_model: 'ggml-large-v3-turbo-q5_0',
      recommended_llm_quant: 'Q4_K_M',
      advisory_notes: [
        'AMD Radeon 780M UMA APU detected: keeping AI memory <= 60% of system RAM preserves >= 4 GB OS headroom.',
      ],
    })),
  checkOfflineMemoryBudget: (
    whisperRamMb: number,
    llmRamMb: number,
    kvCacheMb: number,
    preset?: PerformancePreset | null
  ) =>
    call<MemoryBudgetCheck>(
      'check_offline_memory_budget',
      {
        whisperRamMb,
        llmRamMb,
        kvCacheMb,
        preset: preset ?? null,
      },
      () => {
        const totalRamMb = 32_768;
        const availableRamMb = 22_528;
        const effectivePreset = preset ?? previewSettings.offline_settings.performance_preset;
        const limitRatio =
          effectivePreset === 'eco' ? 0.45 : effectivePreset === 'performance' ? 0.72 : 0.6;
        const osHeadroomCap = Math.max(0, totalRamMb - 4096);
        const budgetLimitMb = Math.min(Math.round(totalRamMb * limitRatio), osHeadroomCap);
        const totalAiMb = whisperRamMb + llmRamMb + kvCacheMb;
        const utilizationPct = Number(((totalAiMb / totalRamMb) * 100).toFixed(1));
        const fitsSafely = totalAiMb <= budgetLimitMb && totalAiMb <= availableRamMb;
        const severity: MemoryBudgetCheck['severity'] = !fitsSafely
          ? 'critical'
          : totalAiMb > budgetLimitMb * 0.85
            ? 'warning'
            : 'ok';
        const message =
          severity === 'ok'
            ? `Fits comfortably within ${effectivePreset} budget (${totalAiMb} MB / ${budgetLimitMb} MB).`
            : severity === 'warning'
              ? `Near ${effectivePreset} RAM budget limit (${totalAiMb} MB / ${budgetLimitMb} MB).`
              : `Exceeds safe RAM budget (${totalAiMb} MB > ${Math.min(budgetLimitMb, availableRamMb)} MB). Lower preset or pick a smaller quant.`;
        return {
          total_ram_mb: totalRamMb,
          available_ram_mb: availableRamMb,
          budget_limit_mb: budgetLimitMb,
          whisper_ram_mb: whisperRamMb,
          llm_ram_mb: llmRamMb,
          kv_cache_mb: kvCacheMb,
          total_ai_mb: totalAiMb,
          utilization_pct: utilizationPct,
          fits_safely: fitsSafely,
          severity,
          message,
        };
      }
    ),
  listLocalLlmModels: () =>
    call<LocalLlmModelEntry[]>('list_local_llm_models', undefined, () =>
      structuredClone(previewLlmModels)
    ),
  downloadLocalLlmModel: async (
    modelId: string,
    onProgress: (progress: ModelDownloadProgress) => void
  ): Promise<LocalLlmModelEntry> => {
    if (isTauriRuntime()) {
      const channel = new Channel<ModelDownloadProgress>();
      channel.onmessage = onProgress;
      return invoke<LocalLlmModelEntry>('download_local_llm_model', {
        modelId,
        onProgress: channel,
      });
    }
    return runPreviewDownload(
      modelId,
      previewLlmModels,
      previewLlmDownloadCancelled,
      onProgress,
      (model, idx) => {
        const updated: LocalLlmModelEntry = {
          ...model,
          installed: true,
          installed_path: `preview://llm-models/${model.filename}`,
          installed_bytes: model.size_bytes,
        };
        previewLlmModels[idx] = updated;
        return updated;
      }
    );
  },
  cancelLocalLlmDownload: (modelId: string) =>
    call<boolean>('cancel_local_llm_download', { modelId }, () => {
      previewLlmDownloadCancelled.add(modelId);
      return true;
    }),
  importLocalGgufModel: (sourcePath: string) =>
    call<LocalLlmModelEntry>('import_local_gguf_model', { sourcePath }, () => {
      const trimmed = sourcePath.trim();
      if (!trimmed || !trimmed.toLowerCase().endsWith('.gguf')) {
        throw new Error('Please select a valid .gguf local LLM model file.');
      }
      const filename = trimmed.split(/[\\/]/).pop() || 'custom-model.gguf';
      const id = filename.replace(/\.gguf$/i, '');
      const imported: LocalLlmModelEntry = {
        id,
        filename,
        display_name: `Imported (${filename})`,
        quantization: 'Custom',
        parameter_size: 'Local',
        size_bytes: 2_500_000_000,
        ram_required_mb: 3_400,
        license: 'Local / Custom',
        recommended: false,
        installed: true,
        installed_path: trimmed,
        installed_bytes: 2_500_000_000,
        download_url: null,
        sha256: null,
        source: 'imported',
      };
      const existingIdx = previewLlmModels.findIndex((m) => m.id === id);
      if (existingIdx >= 0) {
        previewLlmModels[existingIdx] = imported;
      } else {
        previewLlmModels = [...previewLlmModels, imported];
      }
      return structuredClone(imported);
    }),
  deleteLocalLlmModel: (modelId: string) =>
    call<boolean>('delete_local_llm_model', { modelId }, () => {
      const idx = previewLlmModels.findIndex((m) => m.id === modelId);
      if (idx < 0) return false;
      if (previewLlmModels[idx].source === 'imported') {
        previewLlmModels = previewLlmModels.filter((m) => m.id !== modelId);
      } else {
        previewLlmModels[idx] = {
          ...previewLlmModels[idx],
          installed: false,
          installed_path: null,
          installed_bytes: null,
        };
      }
      return true;
    }),
  createOfflineProviderPreset: (
    kind: ProviderKind,
    baseUrl?: string | null,
    defaultModel?: string | null
  ) =>
    call<ProviderConfig>(
      'create_offline_provider_preset',
      {
        kind,
        baseUrl: baseUrl ?? null,
        defaultModel: defaultModel ?? null,
      },
      () => {
        if (!isLocalProviderKind(kind)) {
          throw new Error(`Provider kind "${kind}" is not a local offline inference engine.`);
        }
        const resolvedUrl = (baseUrl?.trim() || defaultBaseUrlForLocalKind(kind)).trim();
        if (!isLoopbackUrl(resolvedUrl)) {
          throw new Error(
            'Strict Offline mode only permits loopback URLs (127.0.0.1 / localhost / [::1]).'
          );
        }
        const id = `local-${kind}`;
        const label =
          kind === 'ollama'
            ? 'Ollama (Local)'
            : kind === 'lm_studio'
              ? 'LM Studio (Local)'
              : 'llama.cpp Server (Local)';
        const fallbackModel =
          kind === 'ollama'
            ? 'qwen2.5:7b-instruct-q4_K_M'
            : kind === 'lm_studio'
              ? 'local-model'
              : 'default';
        const cfg: ProviderConfig = {
          id,
          name: label,
          kind,
          enabled: true,
          base_url: resolvedUrl,
          default_model: defaultModel?.trim() || fallbackModel,
          live_model: null,
          pricing_tier: 'local_free',
          paid_consent_acknowledged: false,
          timeout_secs: 60,
          temperature: 0.4,
          max_output_tokens: 2048,
          secret_key_id: `provider_${id}`,
        };
        const existingIdx = previewProviders.findIndex((p) => p.id === id);
        if (existingIdx >= 0) {
          previewProviders[existingIdx] = cfg;
        } else {
          previewProviders = [...previewProviders, cfg];
        }
        return structuredClone(cfg);
      }
    ),
};
