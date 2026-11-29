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
  LiveEvent,
  ModelInfo,
  OverlaySettings,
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

const DEFAULT_SETTINGS: AppSettings = {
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

export function isUpcomingLocalKind(kind: ProviderKind): boolean {
  return kind === 'ollama' || kind === 'lm_studio' || kind === 'llama_cpp_server';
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
    const host = parsed.hostname.replace(/\.$/, '').toLowerCase();
    return host === 'localhost' || host === '127.0.0.1' || host === '::1' || host === '[::1]';
  } catch {
    return false;
  }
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
        title: 'Preview Live Session',
        mode: previewSettings.app_mode,
        model_id: previewSettings.live_model,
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
};
