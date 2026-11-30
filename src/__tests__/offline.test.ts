import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  canSendImagesInCurrentMode,
  canStartOfflineSession,
  DEFAULT_OFFLINE_AI_SETTINGS,
  DEFAULT_SETTINGS,
  defaultCapabilitiesForKind,
  echoApi,
  isLocalProviderKind,
} from '../lib/tauri';
import { en } from '../i18n/en';
import { DashboardView } from '../views/DashboardView';
import { LiveSessionView } from '../views/LiveSessionView';
import { LocalModelsView } from '../views/LocalModelsView';
import { ProvidersView } from '../views/ProvidersView';
import type {
  AppSettings,
  LocalLlmModelEntry,
  ModelDownloadProgress,
  ProviderSummary,
  UsageSnapshot,
} from '../types/echo';

const emptyUsage: UsageSnapshot = {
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

function makeLocalOllamaSummary(baseUrl = 'http://127.0.0.1:11434'): ProviderSummary {
  return {
    config: {
      id: 'local-ollama',
      name: 'Ollama (Local)',
      kind: 'ollama',
      enabled: true,
      base_url: baseUrl,
      default_model: 'qwen2.5:7b-instruct-q4_K_M',
      live_model: null,
      pricing_tier: 'local_free',
      paid_consent_acknowledged: false,
      timeout_secs: 60,
      temperature: 0.4,
      max_output_tokens: 2048,
      secret_key_id: 'provider_local-ollama',
    },
    capabilities: defaultCapabilitiesForKind('ollama'),
    has_secret: false,
    secret_masked: null,
  };
}

describe('offline AI defaults and session readiness guards', () => {
  it('matches Rust OfflineAiSettings defaults and enforces strict offline guards', () => {
    expect(DEFAULT_OFFLINE_AI_SETTINGS).toEqual({
      strict_offline: true,
      performance_preset: 'balanced',
      models_dir: null,
      active_llm_model_id: null,
      gpu_layers: null,
      context_length: null,
      allow_lan_local_endpoints: false,
    });
    expect(DEFAULT_SETTINGS.offline_settings).toEqual(DEFAULT_OFFLINE_AI_SETTINGS);
    expect(isLocalProviderKind('ollama')).toBe(true);
    expect(isLocalProviderKind('lm_studio')).toBe(true);
    expect(isLocalProviderKind('llama_cpp_server')).toBe(true);
    expect(isLocalProviderKind('open_ai')).toBe(false);

    const localSummary = makeLocalOllamaSummary();
    const geminiSummary: ProviderSummary = {
      ...localSummary,
      config: { ...localSummary.config, id: 'default-gemini', kind: 'gemini', base_url: null },
      capabilities: defaultCapabilitiesForKind('gemini'),
    };

    const offlineValid: AppSettings = {
      ...DEFAULT_SETTINGS,
      processing_mode: 'offline',
      active_stt_engine: 'whisper_server',
      active_llm_provider_id: 'local-ollama',
    };
    expect(canStartOfflineSession(offlineValid, [localSummary, geminiSummary])).toBe(true);
    expect(canSendImagesInCurrentMode(offlineValid, geminiSummary)).toBe(false);

    const cloudProviderInOffline: AppSettings = {
      ...offlineValid,
      active_llm_provider_id: 'default-gemini',
    };
    expect(canStartOfflineSession(cloudProviderInOffline, [localSummary, geminiSummary])).toBe(false);

    const remoteUrlSummary = makeLocalOllamaSummary('https://remote.example.com/v1');
    expect(canStartOfflineSession(offlineValid, [remoteUrlSummary])).toBe(false);
  });
});

describe('offline AI preview command fallbacks', () => {
  it('detects local LLM engines, hardware profile, memory budget, and GGUF model lifecycle', async () => {
    const engines = await echoApi.detectLocalLlmEngines();
    expect(engines.map((e) => e.kind)).toEqual(['ollama', 'lm_studio', 'llama_cpp_server']);
    expect(engines[0].reachable).toBe(true);

    const hw = await echoApi.getHardwareProfile();
    expect(hw.total_ram_mb).toBeGreaterThan(0);
    expect(hw.vulkan_devices.length).toBeGreaterThan(0);

    const okBudget = await echoApi.checkOfflineMemoryBudget(1400, 4200, 512, 'balanced');
    expect(okBudget.fits_safely).toBe(true);
    expect(okBudget.severity).toBe('ok');

    const criticalBudget = await echoApi.checkOfflineMemoryBudget(2200, 20000, 1024, 'eco');
    expect(criticalBudget.fits_safely).toBe(false);
    expect(criticalBudget.severity).toBe('critical');

    const llmModels = await echoApi.listLocalLlmModels();
    expect(llmModels.length).toBeGreaterThanOrEqual(4);
    const targetId = llmModels[0].id;

    const events: ModelDownloadProgress[] = [];
    const downloaded = await echoApi.downloadLocalLlmModel(targetId, (p) => events.push(p));
    expect(downloaded.installed).toBe(true);
    expect(events[events.length - 1].status).toBe('completed');

    expect(await echoApi.deleteLocalLlmModel(targetId)).toBe(true);
    const afterDel = await echoApi.listLocalLlmModels();
    expect(afterDel.find((m) => m.id === targetId)?.installed).toBe(false);

    const cancelPromise = echoApi.downloadLocalLlmModel(targetId, () => undefined);
    expect(await echoApi.cancelLocalLlmDownload(targetId)).toBe(true);
    await expect(cancelPromise).rejects.toThrow(/cancelled/i);

    await expect(echoApi.importLocalGgufModel('/tmp/not-a-gguf.bin')).rejects.toThrow();
    const imported = await echoApi.importLocalGgufModel('/models/local-qwen.gguf');
    expect(imported.installed).toBe(true);
    expect(imported.source).toBe('imported');
    expect(await echoApi.deleteLocalLlmModel('local-qwen')).toBe(true);

    const preset = await echoApi.createOfflineProviderPreset(
      'ollama',
      'http://127.0.0.1:11434',
      'qwen2.5:7b-instruct-q4_K_M'
    );
    expect(preset.kind).toBe('ollama');
    expect(preset.pricing_tier).toBe('local_free');

    await expect(
      echoApi.createOfflineProviderPreset('ollama', 'https://remote.example.com')
    ).rejects.toThrow();
  });
});

describe('Milestone 3 Offline AI UI views', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('ProvidersView enables Offline mode and runs 1-Click Setup for local inference engines', async () => {
    const onUpdateSettings = vi.fn().mockResolvedValue(undefined);
    const onProvidersChanged = vi.fn();
    const localSummary = makeLocalOllamaSummary();

    vi.spyOn(echoApi, 'detectLocalLlmEngines').mockResolvedValue([
      {
        kind: 'ollama',
        name: 'Ollama',
        base_url: 'http://127.0.0.1:11434',
        reachable: true,
        loading: false,
        status_message: 'Ollama running locally',
        models: ['qwen2.5:7b-instruct-q4_K_M'],
        latency_ms: 9,
      },
    ]);
    const presetSpy = vi
      .spyOn(echoApi, 'createOfflineProviderPreset')
      .mockResolvedValue(localSummary.config);
    vi.spyOn(echoApi, 'listProviders').mockResolvedValue([localSummary]);

    render(
      React.createElement(ProvidersView, {
        settings: DEFAULT_SETTINGS,
        providers: [localSummary],
        t: en,
        onUpdateSettings,
        onProvidersChanged,
      })
    );

    expect(screen.getByText(en.providers.modeOffline)).toBeTruthy();
    expect(screen.queryByText(en.providers.upcomingBadge)).toBeNull();
    expect(await screen.findByText('Ollama running locally')).toBeTruthy();

    const setupBtn = screen.getByRole('button', { name: en.providers.setupAndActivate });
    await act(async () => {
      fireEvent.click(setupBtn);
    });

    expect(presetSpy).toHaveBeenCalledWith(
      'ollama',
      'http://127.0.0.1:11434',
      'qwen2.5:7b-instruct-q4_K_M'
    );
    expect(onUpdateSettings).toHaveBeenCalledWith(
      expect.objectContaining({
        processing_mode: 'offline',
        active_llm_provider_id: 'local-ollama',
      })
    );
  });

  it('LocalModelsView Offline LLM & Hardware tab renders UMA budget, presets, and GGUF pause/cancel cleanly', async () => {
    const sampleGguf: LocalLlmModelEntry = {
      id: 'qwen2.5-7b-instruct-q4_k_m',
      filename: 'qwen2.5-7b-instruct-q4_k_m.gguf',
      display_name: 'Qwen 2.5 7B Instruct (Q4_K_M)',
      quantization: 'Q4_K_M',
      parameter_size: '7B',
      size_bytes: 4_683_070_000,
      ram_required_mb: 5800,
      license: 'Apache-2.0',
      recommended: true,
      installed: false,
      installed_path: null,
      installed_bytes: null,
      download_url: 'https://huggingface.co/Qwen/test.gguf',
      sha256: 'a'.repeat(64),
      source: 'catalog',
    };

    vi.spyOn(echoApi, 'listSttModels').mockResolvedValue([]);
    vi.spyOn(echoApi, 'listLocalLlmModels').mockResolvedValue([sampleGguf]);
    vi.spyOn(echoApi, 'getHardwareProfile').mockResolvedValue({
      cpu_brand: 'AMD Ryzen 7 7840HS',
      physical_cores: 8,
      logical_cores: 16,
      total_ram_mb: 32768,
      available_ram_mb: 24000,
      os_name: 'Linux',
      vulkan_available: true,
      vulkan_devices: [
        {
          name: 'AMD Radeon 780M Graphics',
          device_type: 'integrated_gpu',
          vendor_id: 0x1002,
          is_uma_apu: true,
          is_amd_radeon_780m: true,
          vulkan_api_version: '1.3.275',
          total_heap_mb: 16384,
          available_heap_mb: 14336,
        },
      ],
      recommended_preset: 'balanced',
      recommended_whisper_model: 'ggml-large-v3-turbo-q5_0',
      recommended_llm_quant: 'Q4_K_M',
      advisory_notes: ['UMA APU headroom safe.'],
    });
    vi.spyOn(echoApi, 'checkOfflineMemoryBudget').mockResolvedValue({
      total_ram_mb: 32768,
      available_ram_mb: 24000,
      budget_limit_mb: 19660,
      whisper_ram_mb: 1400,
      llm_ram_mb: 5800,
      kv_cache_mb: 512,
      total_ai_mb: 7712,
      utilization_pct: 23.5,
      fits_safely: true,
      severity: 'ok',
      message: 'Fits comfortably within balanced budget.',
    });

    let emitProgress: ((p: ModelDownloadProgress) => void) | null = null;
    let rejectDownload: ((err: Error) => void) | null = null;
    vi.spyOn(echoApi, 'downloadLocalLlmModel').mockImplementation((_id, onProgress) => {
      emitProgress = onProgress;
      return new Promise<LocalLlmModelEntry>((_res, rej) => {
        rejectDownload = rej;
      });
    });
    vi.spyOn(echoApi, 'cancelLocalLlmDownload').mockImplementation(async () => {
      emitProgress?.({
        model_id: sampleGguf.id,
        downloaded_bytes: 1_000_000,
        total_bytes: sampleGguf.size_bytes,
        status: 'cancelled',
        error: null,
      });
      rejectDownload?.(new Error('Model download cancelled.'));
      return true;
    });

    const onUpdateSettings = vi.fn().mockResolvedValue(undefined);
    const { container } = render(
      React.createElement(LocalModelsView, {
        settings: DEFAULT_SETTINGS,
        t: en,
        onUpdateSettings,
      })
    );

    const llmTab = screen.getByRole('button', { name: en.localModels.tabLlmHardware });
    await act(async () => {
      fireEvent.click(llmTab);
    });

    expect(await screen.findByText('AMD Radeon 780M Graphics')).toBeTruthy();
    expect(screen.getByText(en.localModels.umaApuBadge)).toBeTruthy();
    expect(screen.getByText(en.localModels.radeon780mBadge)).toBeTruthy();
    expect(screen.getByText(en.localModels.budgetOk)).toBeTruthy();
    expect(screen.getByText(en.localModels.sha256Verified)).toBeTruthy();

    const ecoBtn = screen.getByRole('button', { name: en.localModels.presets.eco });
    await act(async () => {
      fireEvent.click(ecoBtn);
    });
    expect(onUpdateSettings).toHaveBeenCalledWith(
      expect.objectContaining({
        offline_settings: expect.objectContaining({ performance_preset: 'eco' }),
      })
    );

    const downloadBtn = await screen.findByRole('button', { name: en.localModels.download });
    await act(async () => {
      fireEvent.click(downloadBtn);
    });
    const pauseBtn = screen.getByRole('button', { name: en.localModels.pause });
    await act(async () => {
      fireEvent.click(pauseBtn);
    });

    expect(screen.getByText(en.localModels.pausedStatus)).toBeTruthy();
    expect(container.querySelector('.bg-rose-500\\/15')).toBeNull();
  });

  it('DashboardView and LiveSessionView display Strict Offline indicator and allow starting offline sessions', async () => {
    const localSummary = makeLocalOllamaSummary();
    const offlineSettings: AppSettings = {
      ...DEFAULT_SETTINGS,
      processing_mode: 'offline',
      active_stt_engine: 'whisper_server',
      active_llm_provider_id: 'local-ollama',
    };
    const onStart = vi.fn();

    render(
      React.createElement(DashboardView, {
        settings: offlineSettings,
        keyStatus: { configured: false, masked: null },
        usage: emptyUsage,
        sessions: [],
        providers: [localSummary],
        t: en,
        onStartListening: onStart,
        onNavigate: () => undefined,
      })
    );

    expect(screen.getAllByText(en.providers.privacyOfflineBadge).length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText(en.dashboard.offlineNoKeyNeeded)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: en.dashboard.quickStart }));
    expect(onStart).toHaveBeenCalledTimes(1);

    cleanup();

    const levelRef = { current: { rms: 0, peak: 0, active: false } };
    const onLiveStart = vi.fn();
    render(
      React.createElement(LiveSessionView, {
        settings: offlineSettings,
        providers: [localSummary],
        sessionState: 'idle',
        levelRef,
        inputTranscript: '',
        detectedQuestion: null,
        streamingAnswer: '',
        turns: [],
        startedAtMs: null,
        usage: emptyUsage,
        t: en,
        onStart: onLiveStart,
        onPauseResume: () => undefined,
        onStop: () => undefined,
        onAnswerNow: () => undefined,
        onClearContext: () => undefined,
        onSendQuery: () => undefined,
      })
    );

    expect(screen.getByText(en.providers.privacyOfflineBadge)).toBeTruthy();
    expect(screen.getByText(en.providers.offlinePrivacyBanner)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: en.live.start }));
    expect(onLiveStart).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      const visionBtn = screen.getByRole('button', { name: en.providers.capVision }) as HTMLButtonElement;
      expect(visionBtn.disabled).toBe(true);
    });
  });
});
