import React from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  canSendImagesInCurrentMode,
  canStartHybridSession,
  clampVadSettings,
  DEFAULT_LOCAL_STT_SETTINGS,
  DEFAULT_SETTINGS,
  DEFAULT_VAD_SETTINGS,
  defaultCapabilitiesForKind,
  echoApi,
  getWhisperCliPlaceholder,
  isLoopbackUrl,
} from '../lib/tauri';
import { en } from '../i18n/en';
import { LocalModelsView } from '../views/LocalModelsView';
import type { LocalSttModel, ModelDownloadProgress } from '../types/echo';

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

describe('isLoopbackUrl security validation', () => {
  it('accepts http/https loopback URLs and rejects non-HTTP schemes, embedded credentials, and remote hosts', () => {
    expect(isLoopbackUrl('http://127.0.0.1:8178')).toBe(true);
    expect(isLoopbackUrl('https://localhost:8178/inference')).toBe(true);
    expect(isLoopbackUrl('http://localhost.:8178')).toBe(true);
    expect(isLoopbackUrl('http://[::1]:8178')).toBe(true);

    expect(isLoopbackUrl('ws://127.0.0.1:8178')).toBe(false);
    expect(isLoopbackUrl('ftp://localhost/model.bin')).toBe(false);
    expect(isLoopbackUrl('file://localhost/etc/passwd')).toBe(false);
    expect(isLoopbackUrl('javascript:alert(1)')).toBe(false);

    expect(isLoopbackUrl('http://user:pass@127.0.0.1:8178')).toBe(false);
    expect(isLoopbackUrl('http://user@localhost:8178')).toBe(false);
    expect(isLoopbackUrl('https://:secret@localhost:8178')).toBe(false);

    expect(isLoopbackUrl('http://0.0.0.0:8178')).toBe(false);
    expect(isLoopbackUrl('http://192.168.1.50:8178')).toBe(false);
    expect(isLoopbackUrl('https://remote.example.com:8178')).toBe(false);
    expect(isLoopbackUrl('')).toBe(false);
    expect(isLoopbackUrl(null)).toBe(false);
    expect(isLoopbackUrl(undefined)).toBe(false);
    expect(isLoopbackUrl('not-a-url')).toBe(false);
  });
});

describe('getWhisperCliPlaceholder platform formatting', () => {
  it('returns OS-appropriate placeholders without assuming Windows on Linux/macOS', () => {
    expect(getWhisperCliPlaceholder('Win32 Windows NT 10.0')).toBe('C:\\whisper\\whisper-cli.exe');
    expect(getWhisperCliPlaceholder('MacIntel Macintosh Darwin')).toBe('/opt/homebrew/bin/whisper-cli');
    expect(getWhisperCliPlaceholder('Linux x86_64')).toBe('/usr/local/bin/whisper-cli');
    expect(getWhisperCliPlaceholder('')).toBe('whisper-cli');
  });
});

describe('preview STT model catalog & lifecycle fallbacks', () => {
  it('aligns preview catalog IDs with crates/local-stt and supports download, cancel, delete, import, and test', async () => {
    const models = await echoApi.listSttModels();
    expect(models.length).toBeGreaterThanOrEqual(7);
    expect(models.some((m) => m.id === 'ggml-tiny-q5_1')).toBe(true);
    expect(models.some((m) => m.id === 'ggml-large-v3-turbo-q8_0')).toBe(true);
    expect(models.some((m) => m.id === 'ggml-large-v3-q5_0')).toBe(true);
    expect(models.some((m) => m.id === DEFAULT_LOCAL_STT_SETTINGS.model_id)).toBe(true);
    for (const m of models) {
      expect(m.sha256).toMatch(/^[0-9a-f]{64}$/);
    }

    const recommended = models.find((m) => m.id === DEFAULT_LOCAL_STT_SETTINGS.model_id);
    expect(recommended?.recommended).toBe(true);
    expect(recommended?.license).toBe('MIT');

    const events: ModelDownloadProgress[] = [];
    const downloaded = await echoApi.downloadSttModel('ggml-tiny-q5_1', (p) => events.push(p));
    expect(downloaded.installed).toBe(true);
    expect(events.length).toBeGreaterThanOrEqual(2);
    expect(events[events.length - 1].status).toBe('completed');

    await echoApi.deleteSttModel('ggml-tiny-q5_1');
    const afterDelete = await echoApi.listSttModels();
    expect(afterDelete.find((m) => m.id === 'ggml-tiny-q5_1')?.installed).toBe(false);

    const cancelEvents: ModelDownloadProgress[] = [];
    const downloadPromise = echoApi.downloadSttModel('ggml-tiny-q5_1', (p) => cancelEvents.push(p));
    await echoApi.cancelModelDownload('ggml-tiny-q5_1');
    await expect(downloadPromise).rejects.toThrow(/cancelled/i);
    expect(cancelEvents[cancelEvents.length - 1]?.status).toBe('cancelled');

    await expect(echoApi.importLocalSttModel('C:\\invalid\\model.txt')).rejects.toThrow();
    const imported = await echoApi.importLocalSttModel('C:\\models\\ggml-custom.bin');
    expect(imported.installed).toBe(true);
    expect(imported.filename).toBe('ggml-custom.bin');

    const status = await echoApi.testLocalStt();
    expect(status.ok).toBe(true);
    expect(status.backend).toBe('whisper_server');
  });
});

describe('LocalModelsView pause/cancel & placeholder behavior', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  const sampleModel: LocalSttModel = {
    id: 'ggml-tiny-q5_1',
    filename: 'ggml-tiny-q5_1.bin',
    display_name: 'Whisper Tiny (Q5_1)',
    size_bytes: 32_200_000,
    ram_required_mb: 125,
    languages: ['auto', 'en'],
    license: 'MIT',
    recommended: false,
    installed: false,
    installed_path: null,
    installed_bytes: null,
    download_url: 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny-q5_1.bin',
    sha256: '',
  };

  it('keeps paused status and avoids red error banner when pausing or cancelling a download', async () => {
    vi.spyOn(echoApi, 'listSttModels').mockResolvedValue([sampleModel]);

    let emitProgress: ((p: ModelDownloadProgress) => void) | null = null;
    let rejectDownload: ((err: Error) => void) | null = null;

    vi.spyOn(echoApi, 'downloadSttModel').mockImplementation((_id, onProgress) => {
      emitProgress = onProgress;
      return new Promise<LocalSttModel>((_resolve, reject) => {
        rejectDownload = reject;
      });
    });
    const cancelSpy = vi.spyOn(echoApi, 'cancelModelDownload').mockImplementation(async () => {
      emitProgress?.({
        model_id: sampleModel.id,
        downloaded_bytes: 10_000_000,
        total_bytes: sampleModel.size_bytes,
        status: 'cancelled',
        error: null,
      });
      rejectDownload?.(new Error('Model download cancelled (partial file kept for resume).'));
    });

    const { container } = render(
      React.createElement(LocalModelsView, {
        settings: DEFAULT_SETTINGS,
        t: en,
        onUpdateSettings: async () => undefined,
      })
    );

    const downloadBtn = await screen.findByRole('button', { name: en.localModels.download });
    await act(async () => {
      fireEvent.click(downloadBtn);
    });

    act(() => {
      emitProgress?.({
        model_id: sampleModel.id,
        downloaded_bytes: 10_000_000,
        total_bytes: sampleModel.size_bytes,
        status: 'downloading',
        error: null,
      });
    });

    const pauseBtn = screen.getByRole('button', { name: en.localModels.pause });
    await act(async () => {
      fireEvent.click(pauseBtn);
    });

    expect(cancelSpy).toHaveBeenCalledWith(sampleModel.id);
    expect(screen.getByText(en.localModels.pausedStatus)).toBeTruthy();
    expect(container.querySelector('.bg-rose-500\\/15')).toBeNull();

    // Resume download and then explicitly click Cancel
    const resumeBtn = screen.getByRole('button', { name: en.localModels.download });
    await act(async () => {
      fireEvent.click(resumeBtn);
    });

    const cancelBtn = screen.getByRole('button', { name: en.common.cancel });
    await act(async () => {
      fireEvent.click(cancelBtn);
    });

    await waitFor(() => {
      expect(screen.queryByText(en.localModels.pausedStatus)).toBeNull();
    });
    expect(container.querySelector('.bg-rose-500\\/15')).toBeNull();
  });

  it('displays error banner when download fails for non-cancellation reasons and uses platform cli placeholder', async () => {
    vi.spyOn(echoApi, 'listSttModels').mockResolvedValue([sampleModel]);
    vi.spyOn(echoApi, 'downloadSttModel').mockRejectedValue(new Error('HTTP 502 Bad Gateway'));

    render(
      React.createElement(LocalModelsView, {
        settings: {
          ...DEFAULT_SETTINGS,
          local_stt: { ...DEFAULT_LOCAL_STT_SETTINGS, backend: 'whisper_cli' },
        },
        t: en,
        onUpdateSettings: async () => undefined,
      })
    );

    const downloadBtn = await screen.findByRole('button', { name: en.localModels.download });
    await act(async () => {
      fireEvent.click(downloadBtn);
    });

    expect(await screen.findByText('HTTP 502 Bad Gateway')).toBeTruthy();

    const cliInput = screen.getByPlaceholderText(getWhisperCliPlaceholder());
    expect(cliInput).toBeTruthy();
  });
});
