import { describe, expect, it } from 'vitest';
import {
  canSendImagesInCurrentMode,
  canStartHybridSession,
  clampVadSettings,
  DEFAULT_LOCAL_STT_SETTINGS,
  DEFAULT_SETTINGS,
  DEFAULT_VAD_SETTINGS,
  defaultCapabilitiesForKind,
  echoApi,
} from '../lib/tauri';
import type { ModelDownloadProgress } from '../types/echo';

describe('hybrid defaults alignment with Rust echo-core', () => {
  it('pins DEFAULT_LOCAL_STT_SETTINGS and DEFAULT_VAD_SETTINGS to Rust defaults and preserves them under clampVadSettings', () => {
    expect(DEFAULT_LOCAL_STT_SETTINGS).toEqual({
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
    });

    expect(DEFAULT_VAD_SETTINGS).toEqual({
      sensitivity: 0.6,
      speech_threshold: 0.015,
      silence_duration_ms: 700,
      pre_roll_ms: 300,
      post_roll_ms: 250,
      max_utterance_ms: 15000,
    });

    expect(clampVadSettings(DEFAULT_VAD_SETTINGS)).toEqual(DEFAULT_VAD_SETTINGS);
  });
});

describe('hybrid privacy & image gating', () => {
  it('defaults hybrid_send_images to false and gates vision in hybrid mode', () => {
    expect(DEFAULT_SETTINGS.local_stt.hybrid_send_images).toBe(false);

    const geminiCaps = defaultCapabilitiesForKind('gemini');
    const groqCaps = defaultCapabilitiesForKind('groq');

    const hybridDefault = {
      ...DEFAULT_SETTINGS,
      processing_mode: 'hybrid' as const,
    };
    expect(canSendImagesInCurrentMode(hybridDefault, geminiCaps)).toBe(false);

    const hybridOptIn = {
      ...hybridDefault,
      local_stt: { ...hybridDefault.local_stt, hybrid_send_images: true },
    };
    expect(canSendImagesInCurrentMode(hybridOptIn, geminiCaps)).toBe(true);
    expect(canSendImagesInCurrentMode(hybridOptIn, groqCaps)).toBe(false);

    expect(canSendImagesInCurrentMode(DEFAULT_SETTINGS, geminiCaps)).toBe(true);
    expect(
      canSendImagesInCurrentMode({ ...DEFAULT_SETTINGS, processing_mode: 'offline' }, geminiCaps)
    ).toBe(false);
  });

  it('validates hybrid session readiness across backends', () => {
    expect(canStartHybridSession(DEFAULT_SETTINGS)).toBe(false);

    const validServer = {
      ...DEFAULT_SETTINGS,
      processing_mode: 'hybrid' as const,
    };
    expect(canStartHybridSession(validServer)).toBe(true);

    const nonLoopbackServer = {
      ...validServer,
      local_stt: { ...validServer.local_stt, server_url: 'https://remote.example.com:8080' },
    };
    expect(canStartHybridSession(nonLoopbackServer)).toBe(false);

    const cliMissingPath = {
      ...validServer,
      local_stt: { ...validServer.local_stt, backend: 'whisper_cli' as const, cli_path: null },
    };
    expect(canStartHybridSession(cliMissingPath)).toBe(false);

    const cliWithPath = {
      ...validServer,
      local_stt: {
        ...validServer.local_stt,
        backend: 'whisper_cli' as const,
        cli_path: 'C:\\whisper\\whisper-cli.exe',
      },
    };
    expect(canStartHybridSession(cliWithPath)).toBe(true);
  });
});

describe('VadSettings clamping', () => {
  it('clamps out-of-range and NaN VAD values to safe bounds', () => {
    const clamped = clampVadSettings({
      sensitivity: 2.5,
      speech_threshold: -0.1,
      silence_duration_ms: 42.4,
      pre_roll_ms: -100,
      post_roll_ms: 9999,
      max_utterance_ms: Number.NaN,
    });

    expect(clamped.sensitivity).toBe(1);
    expect(clamped.speech_threshold).toBe(0.001);
    expect(clamped.silence_duration_ms).toBe(150);
    expect(clamped.pre_roll_ms).toBe(0);
    expect(clamped.post_roll_ms).toBe(2000);
    expect(clamped.max_utterance_ms).toBe(DEFAULT_VAD_SETTINGS.max_utterance_ms);
  });
});

describe('preview STT model catalog & lifecycle fallbacks', () => {
  it('lists official whisper.cpp GGML models and supports download, delete, import, and test', async () => {
    const models = await echoApi.listSttModels();
    expect(models.length).toBeGreaterThanOrEqual(6);
    expect(models.some((m) => m.id === 'tiny-q5_1')).toBe(true);
    expect(models.some((m) => m.id === 'large-v3-q5_0')).toBe(true);

    const recommended = models.find((m) => m.id === 'large-v3-turbo-q5_0');
    expect(recommended?.recommended).toBe(true);
    expect(recommended?.license).toBe('MIT');

    const events: ModelDownloadProgress[] = [];
    const downloaded = await echoApi.downloadSttModel('tiny-q5_1', (p) => events.push(p));
    expect(downloaded.installed).toBe(true);
    expect(events.length).toBeGreaterThanOrEqual(2);
    expect(events[events.length - 1].status).toBe('completed');

    await echoApi.deleteSttModel('tiny-q5_1');
    const afterDelete = await echoApi.listSttModels();
    expect(afterDelete.find((m) => m.id === 'tiny-q5_1')?.installed).toBe(false);

    await expect(echoApi.importLocalSttModel('C:\\invalid\\model.txt')).rejects.toThrow();
    const imported = await echoApi.importLocalSttModel('C:\\models\\ggml-custom.bin');
    expect(imported.installed).toBe(true);
    expect(imported.filename).toBe('ggml-custom.bin');

    const status = await echoApi.testLocalStt();
    expect(status.ok).toBe(true);
    expect(status.backend).toBe('whisper_server');
  });
});
