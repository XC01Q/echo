export type ThemeMode = 'dark' | 'light';

export type UiLanguage = 'en' | 'uk' | 'ru';

export type BillingTier = 'free_only' | 'credits_paid';

export type ProcessingMode = 'cloud' | 'hybrid' | 'offline';

export type ProviderKind =
  | 'gemini'
  | 'open_ai'
  | 'anthropic'
  | 'open_router'
  | 'groq'
  | 'deep_seek'
  | 'open_ai_compatible'
  | 'ollama'
  | 'lm_studio'
  | 'llama_cpp_server';

export type PricingTier =
  | 'local_free'
  | 'verified_free_tier'
  | 'potentially_paid'
  | 'unknown_pricing';

export interface ProviderCapabilities {
  native_audio: boolean;
  text_input: boolean;
  text_output: boolean;
  vision: boolean;
  streaming: boolean;
  function_calling: boolean;
  session_resumption: boolean;
  transcription: boolean;
  usage_accounting: boolean;
  local_inference: boolean;
  model_discovery: boolean;
  max_context_tokens: number | null;
}

export interface ProviderConfig {
  id: string;
  name: string;
  kind: ProviderKind;
  enabled: boolean;
  base_url: string | null;
  default_model: string;
  live_model: string | null;
  pricing_tier: PricingTier;
  paid_consent_acknowledged: boolean;
  timeout_secs: number;
  temperature: number | null;
  max_output_tokens: number | null;
  secret_key_id: string;
}

export interface ProviderSummary {
  config: ProviderConfig;
  capabilities: ProviderCapabilities;
  has_secret: boolean;
  secret_masked: string | null;
}

export type ProviderHealthStatus = 'unknown' | 'healthy' | 'degraded' | 'unhealthy' | 'disabled';

export interface ProviderHealth {
  provider_id: string;
  status: ProviderHealthStatus;
  latency_ms: number | null;
  message: string;
  checked_at: number;
}

export interface DiscoveredModel {
  id: string;
  display_name: string;
  provider_id: string;
  capabilities: ProviderCapabilities;
  pricing_tier: PricingTier;
  deprecated: boolean;
  notes: string;
}

export interface ProviderUsageSnapshot {
  provider_id: string;
  requests_count: number;
  prompt_tokens: number;
  response_tokens: number;
  total_tokens: number;
  estimated_cost_usd: number;
  is_local_estimate: boolean;
  halted_429: boolean;
}

export type SessionState =
  | 'idle'
  | 'connecting'
  | 'ready'
  | 'listening'
  | 'processing'
  | 'responding'
  | 'paused'
  | 'reconnecting'
  | 'quota_exceeded'
  | 'error'
  | 'stopped';

export type AppMode =
  | 'auto_answer'
  | 'manual_answer'
  | 'live_transcription'
  | 'meeting_assistant'
  | 'study_assistant'
  | 'translation'
  | 'screen_assistant'
  | 'text_assistant';

export type AnswerProfile =
  | 'quick'
  | 'short'
  | 'detailed'
  | 'technical'
  | 'student'
  | 'professional'
  | 'custom';

export type LanguagePreference =
  | { kind: 'auto' }
  | { kind: 'ukrainian' }
  | { kind: 'russian' }
  | { kind: 'english' }
  | { kind: 'other'; value: string };

export type AudioMode =
  | { kind: 'system_audio' }
  | { kind: 'microphone' }
  | { kind: 'combined' }
  | { kind: 'application_process'; pid: number; name: string };

export type AudioDeviceKind = 'render_loopback' | 'microphone' | 'monitor_source';

export interface AudioDeviceInfo {
  id: string;
  name: string;
  kind: AudioDeviceKind;
  is_default: boolean;
  is_bluetooth_hfp: boolean;
  is_usb_interface: boolean;
  sample_rate: number;
  channels: number;
}

export interface AudioProcessInfo {
  pid: number;
  name: string;
}

export interface ShortcutSettings {
  toggle_listening: string;
  pause_resume: string;
  answer_now: string;
  toggle_overlay: string;
  capture_screenshot: string;
  clear_context: string;
}

export interface OverlaySettings {
  always_on_top: boolean;
  opacity: number;
  font_size_px: number;
  x: number | null;
  y: number | null;
  width: number;
  height: number;
  collapsed: boolean;
}

export interface ScreenCaptureSettings {
  enabled: boolean;
  interval_secs: number;
  jpeg_quality: number;
  max_dimension_px: number;
  change_threshold: number;
}

export interface PrivacySettings {
  save_raw_audio: boolean;
  save_transcripts: boolean;
  acknowledged_cloud_processing: boolean;
}

export interface UsageLimits {
  max_session_minutes: number;
  max_daily_requests: number;
  max_estimated_usd: number;
  stop_on_limit: boolean;
}

export interface VadSettings {
  sensitivity: number;
  speech_threshold: number;
  silence_duration_ms: number;
  pre_roll_ms: number;
  post_roll_ms: number;
  max_utterance_ms: number;
}

export type LocalSttBackendKind = 'whisper_server' | 'whisper_cli' | 'whisper_in_process';

export interface LocalSttSettings {
  backend: LocalSttBackendKind;
  model_id: string;
  language: string;
  threads: number;
  use_gpu: boolean;
  server_url: string | null;
  cli_path: string | null;
  models_dir: string | null;
  hybrid_send_images: boolean;
  question_debounce_ms: number;
  context_window_turns: number;
}

export interface LocalSttModel {
  id: string;
  filename: string;
  display_name: string;
  size_bytes: number;
  ram_required_mb: number;
  languages: string[];
  license: string;
  recommended: boolean;
  installed: boolean;
  installed_path: string | null;
  installed_bytes: number | null;
  download_url: string;
  sha256: string;
}

export type ModelDownloadStatus =
  | 'queued'
  | 'downloading'
  | 'paused'
  | 'completed'
  | 'cancelled'
  | 'error';

export interface ModelDownloadProgress {
  model_id: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  status: ModelDownloadStatus;
  error: string | null;
}

export interface LocalSttStatus {
  ok: boolean;
  backend: LocalSttBackendKind;
  message: string;
  latency_ms: number | null;
}

export type PerformancePreset = 'eco' | 'balanced' | 'performance' | 'custom';

export interface OfflineAiSettings {
  strict_offline: boolean;
  performance_preset: PerformancePreset;
  models_dir: string | null;
  active_llm_model_id: string | null;
  gpu_layers: number | null;
  context_length: number | null;
  allow_lan_local_endpoints: boolean;
}

export interface LocalLlmEngineStatus {
  kind: ProviderKind;
  name: string;
  base_url: string;
  reachable: boolean;
  loading: boolean;
  status_message: string;
  models: string[];
  latency_ms: number | null;
}

export type VulkanDeviceType = 'integrated_gpu' | 'discrete_gpu' | 'cpu' | 'other';

export interface VulkanDeviceInfo {
  name: string;
  device_type: VulkanDeviceType;
  vendor_id: number;
  is_uma_apu: boolean;
  is_amd_radeon_780m: boolean;
  vulkan_api_version: string;
  total_heap_mb: number | null;
  available_heap_mb: number | null;
}

export interface HardwareProfile {
  cpu_brand: string;
  physical_cores: number;
  logical_cores: number;
  total_ram_mb: number;
  available_ram_mb: number;
  os_name: string;
  vulkan_available: boolean;
  vulkan_devices: VulkanDeviceInfo[];
  recommended_preset: PerformancePreset;
  recommended_whisper_model: string;
  recommended_llm_quant: string;
  advisory_notes: string[];
}

export type MemoryBudgetSeverity = 'ok' | 'warning' | 'critical';

export interface MemoryBudgetCheck {
  total_ram_mb: number;
  available_ram_mb: number;
  budget_limit_mb: number;
  whisper_ram_mb: number;
  llm_ram_mb: number;
  kv_cache_mb: number;
  total_ai_mb: number;
  utilization_pct: number;
  fits_safely: boolean;
  severity: MemoryBudgetSeverity;
  message: string;
}

export type LocalLlmModelSource = 'catalog' | 'imported';

export interface LocalLlmModelEntry {
  id: string;
  filename: string;
  display_name: string;
  quantization: string;
  parameter_size: string;
  size_bytes: number;
  ram_required_mb: number;
  license: string;
  recommended: boolean;
  installed: boolean;
  installed_path: string | null;
  installed_bytes: number | null;
  download_url: string | null;
  sha256: string | null;
  source: LocalLlmModelSource;
}

export interface AppSettings {
  onboarding_completed: boolean;
  billing_tier: BillingTier;
  live_model: string;
  text_model: string;
  app_mode: AppMode;
  answer_profile: AnswerProfile;
  response_language: LanguagePreference;
  ui_language: UiLanguage;
  theme: ThemeMode;
  reduced_power_mode: boolean;
  custom_instructions: string | null;
  domain_topic: string | null;
  active_workspace_id: string | null;
  audio_mode: AudioMode;
  system_device_id: string | null;
  mic_device_id: string | null;
  overlay: OverlaySettings;
  shortcuts: ShortcutSettings;
  screen_capture: ScreenCaptureSettings;
  privacy: PrivacySettings;
  usage_limits: UsageLimits;
  mute_model_audio_output: boolean;
  processing_mode: ProcessingMode;
  active_llm_provider_id: string | null;
  active_vision_provider_id: string | null;
  active_stt_engine: string;
  vad: VadSettings;
  local_stt: LocalSttSettings;
  offline_settings: OfflineAiSettings;
}

export interface ApiKeyStatus {
  configured: boolean;
  masked: string | null;
}

export interface ApiKeyVerificationResult {
  valid: boolean;
  message: string;
  latency_ms?: number;
}

export interface ModelInfo {
  id: string;
  display_name: string;
  supports_live_api: boolean;
  supports_native_audio: boolean;
  supports_text_endpoint: boolean;
  supports_vision: boolean;
  supports_thinking: boolean;
  free_tier_available: boolean;
  deprecated: boolean;
  notes: string;
}

export interface UsageSnapshot {
  billing_tier: BillingTier;
  sessions_count: number;
  audio_seconds_sent: number;
  image_frames_sent: number;
  requests_count: number;
  prompt_tokens: number;
  response_tokens: number;
  total_tokens: number;
  estimated_cost_usd: number;
  is_local_estimate: boolean;
  limit_warning: string | null;
}

export interface SessionRecord {
  id: string;
  title: string;
  mode: AppMode;
  model_id: string;
  workspace_id: string | null;
  started_at: number;
  ended_at: number | null;
  duration_secs: number;
  total_tokens: number;
}

export interface ConversationTurn {
  id: string;
  session_id: string;
  role: string;
  content: string;
  detected_question: string | null;
  created_at: number;
}

export type ErrorCategory =
  | 'authentication'
  | 'quota_exhausted'
  | 'rate_limited'
  | 'billing_blocked'
  | 'network'
  | 'web_socket'
  | 'audio_device'
  | 'screen_capture'
  | 'storage'
  | 'configuration'
  | 'protocol'
  | 'internal';

export interface EchoErrorPayload {
  category: ErrorCategory;
  code: string;
  message: string;
  recovery_hint: string | null;
  recoverable: boolean;
}

export type LiveEvent =
  | { type: 'state_changed'; state: SessionState; detail: string | null }
  | { type: 'audio_level'; rms: number; peak: number; active: boolean }
  | { type: 'input_transcript'; text: string; is_final: boolean; timestamp_ms: number }
  | { type: 'question_detected'; turn_id: string; question: string }
  | { type: 'output_transcript_delta'; turn_id: string; delta: string }
  | { type: 'output_turn_complete'; turn_id: string; full_text: string }
  | { type: 'interrupted'; turn_id: string | null }
  | { type: 'usage_update'; snapshot: UsageSnapshot }
  | {
      type: 'latency_update';
      capture_ms: number;
      ws_rtt_ms: number | null;
      first_token_ms: number | null;
    }
  | { type: 'warning'; code: string; message: string }
  | { type: 'error'; error: EchoErrorPayload };

export interface Workspace {
  id: string;
  name: string;
  description: string | null;
  created_at: number;
  document_count?: number;
}

export interface WorkspaceDocument {
  id: string;
  workspace_id: string;
  filename: string;
  mime_type: string;
  size_bytes: number;
  files_api_uri: string | null;
  status: string;
  created_at: number;
}

export interface ScreenTarget {
  id: string;
  name: string;
  kind: 'display' | 'window';
  width: number;
  height: number;
}

export interface ComponentHealth {
  name: string;
  status: 'ok' | 'degraded' | 'error' | 'idle';
  detail: string;
}

export interface DiagnosticLogEntry {
  timestamp: number;
  level: 'info' | 'warn' | 'error';
  component: string;
  message: string;
}

export interface DiagnosticsSnapshot {
  components: ComponentHealth[];
  capture_latency_ms: number | null;
  ws_rtt_ms: number | null;
  first_token_ms: number | null;
  dropped_audio_frames: number;
  logs: DiagnosticLogEntry[];
  platform: string;
  app_version: string;
}
