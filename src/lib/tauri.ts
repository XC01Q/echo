import { Channel, invoke } from '@tauri-apps/api/core';
import type {
  ApiKeyStatus,
  ApiKeyVerificationResult,
  AppSettings,
  AudioDeviceInfo,
  AudioProcessInfo,
  ConversationTurn,
  DiagnosticsSnapshot,
  LiveEvent,
  ModelInfo,
  OverlaySettings,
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
};
