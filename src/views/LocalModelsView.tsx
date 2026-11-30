import React, { useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  Cpu,
  Download,
  FolderInput,
  HardDrive,
  Pause,
  RefreshCw,
  Shield,
  Sliders,
  Sparkles,
  Trash2,
  Wifi,
  X,
} from 'lucide-react';
import type { TranslationDict } from '../i18n';
import {
  clampVadSettings,
  DEFAULT_LOCAL_STT_SETTINGS,
  DEFAULT_VAD_SETTINGS,
  echoApi,
  getWhisperCliPlaceholder,
  isLoopbackUrl,
} from '../lib/tauri';
import type {
  AppSettings,
  LocalSttBackendKind,
  LocalSttModel,
  LocalSttStatus,
  ModelDownloadProgress,
  ModelDownloadStatus,
  VadSettings,
} from '../types/echo';
import { OfflineLlmPanel } from '../components/OfflineLlmPanel';

interface LocalModelsViewProps {
  settings: AppSettings;
  t: TranslationDict;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
}

function formatBytes(bytes: number): string {
  if (bytes >= 1_000_000_000) {
    return `${(bytes / 1_000_000_000).toFixed(2)} GB`;
  }
  if (bytes >= 1_000_000) {
    return `${(bytes / 1_000_000).toFixed(1)} MB`;
  }
  return `${Math.round(bytes / 1000)} KB`;
}

export const LocalModelsView: React.FC<LocalModelsViewProps> = ({
  settings,
  t,
  onUpdateSettings,
}) => {
  const [models, setModels] = useState<LocalSttModel[]>([]);
  const [loading, setLoading] = useState(true);
  const [progressById, setProgressById] = useState<Record<string, ModelDownloadProgress>>({});
  const [importPath, setImportPath] = useState('');
  const [sttStatus, setSttStatus] = useState<LocalSttStatus | null>(null);
  const [testing, setTesting] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [activeSection, setActiveSection] = useState<'stt' | 'llm'>('stt');
  const cancelIntentRef = useRef<Record<string, 'paused' | 'cancelled'>>({});

  const loadModels = async () => {
    setLoading(true);
    try {
      const list = await echoApi.listSttModels();
      setModels(list);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadModels().catch(() => undefined);
  }, []);

  const handleDownload = async (modelId: string) => {
    setErrorMsg(null);
    delete cancelIntentRef.current[modelId];
    const progressState: { latestStatus: ModelDownloadStatus } = {
      latestStatus: 'downloading',
    };
    setProgressById((prev) => ({
      ...prev,
      [modelId]: {
        model_id: modelId,
        downloaded_bytes: prev[modelId]?.status === 'paused' ? prev[modelId].downloaded_bytes : 0,
        total_bytes: prev[modelId]?.total_bytes ?? null,
        status: 'downloading',
        error: null,
      },
    }));
    try {
      const updated = await echoApi.downloadSttModel(modelId, (prog) => {
        const intent = cancelIntentRef.current[modelId];
        if (prog.status === 'cancelled') {
          progressState.latestStatus = intent ?? 'cancelled';
          setProgressById((prev) => {
            const current = prev[modelId];
            if (intent === 'paused' || current?.status === 'paused') {
              return {
                ...prev,
                [modelId]: { ...prog, status: 'paused', error: null },
              };
            }
            return { ...prev, [modelId]: prog };
          });
          return;
        }
        if (intent && prog.status === 'downloading') {
          return;
        }
        progressState.latestStatus = prog.status;
        setProgressById((prev) => ({ ...prev, [modelId]: prog }));
      });
      delete cancelIntentRef.current[modelId];
      setModels((prev) => prev.map((m) => (m.id === updated.id ? updated : m)));
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      const intent = cancelIntentRef.current[modelId];
      const isUserCancellation =
        Boolean(intent) ||
        progressState.latestStatus === 'cancelled' ||
        progressState.latestStatus === 'paused' ||
        /download cancelled/i.test(msg);

      if (isUserCancellation) {
        setProgressById((prev) => {
          const current = prev[modelId];
          if (!current) return prev;
          const targetStatus =
            intent === 'paused' || current.status === 'paused' ? 'paused' : 'cancelled';
          if (current.status === targetStatus && current.error === null) {
            return prev;
          }
          return {
            ...prev,
            [modelId]: { ...current, status: targetStatus, error: null },
          };
        });
        return;
      }
      setErrorMsg(msg);
    }
  };

  const handlePauseOrCancelDownload = async (
    modelId: string,
    targetStatus: 'paused' | 'cancelled'
  ) => {
    cancelIntentRef.current[modelId] = targetStatus;
    setProgressById((prev) => {
      const current = prev[modelId];
      if (!current || current.status === 'completed') return prev;
      return {
        ...prev,
        [modelId]: { ...current, status: targetStatus, error: null },
      };
    });
    try {
      await echoApi.cancelModelDownload(modelId);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const handleDeleteModel = async (modelId: string) => {
    setErrorMsg(null);
    delete cancelIntentRef.current[modelId];
    try {
      await echoApi.deleteSttModel(modelId);
      setModels((prev) =>
        prev.map((m) =>
          m.id === modelId
            ? { ...m, installed: false, installed_path: null, installed_bytes: null }
            : m
        )
      );
      setProgressById((prev) => {
        const next = { ...prev };
        delete next[modelId];
        return next;
      });
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const handleImportModel = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    if (!importPath.trim()) return;
    try {
      const imported = await echoApi.importLocalSttModel(importPath.trim());
      setModels((prev) => {
        const exists = prev.some((m) => m.id === imported.id);
        return exists ? prev.map((m) => (m.id === imported.id ? imported : m)) : [...prev, imported];
      });
      setImportPath('');
      await updateLocalStt({ model_id: imported.id });
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  const updateLocalStt = async (patch: Partial<AppSettings['local_stt']>) => {
    const nextLocalStt = { ...settings.local_stt, ...patch };
    const nextActiveEngine =
      patch.backend && settings.processing_mode === 'hybrid'
        ? patch.backend
        : settings.active_stt_engine;
    await onUpdateSettings({
      ...settings,
      active_stt_engine: nextActiveEngine,
      local_stt: nextLocalStt,
    });
  };

  const updateVad = async (patch: Partial<VadSettings>) => {
    const clamped = clampVadSettings({ ...settings.vad, ...patch });
    await onUpdateSettings({ ...settings, vad: clamped });
  };

  const handleTestStt = async () => {
    setErrorMsg(null);
    setTesting(true);
    try {
      const res = await echoApi.testLocalStt();
      setSttStatus(res);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setTesting(false);
    }
  };

  const serverUrlInvalid =
    settings.local_stt.backend === 'whisper_server' &&
    !isLoopbackUrl(settings.local_stt.server_url);

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold">{t.localModels.title}</h1>
          <p className="text-sm echo-text-muted">{t.localModels.subtitle}</p>
        </div>
        <button
          onClick={() => loadModels().catch(() => undefined)}
          className="px-3 py-2 rounded-lg echo-surface-elevated border text-xs font-medium flex items-center gap-1.5 hover:border-indigo-500/50"
        >
          <RefreshCw className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} />
          {t.common.refresh}
        </button>
      </div>

      {errorMsg && (
        <div className="px-4 py-2.5 rounded-xl bg-rose-500/15 border border-rose-500/30 text-xs text-rose-300 flex items-center justify-between">
          <span>{errorMsg}</span>
          <button onClick={() => setErrorMsg(null)} className="underline">
            {t.common.close}
          </button>
        </div>
      )}

      <div className="flex flex-wrap gap-2 border-b border-[var(--border-subtle)] pb-3">
        <button
          type="button"
          onClick={() => setActiveSection('stt')}
          className={`px-3.5 py-2 rounded-lg text-xs font-medium border transition ${
            activeSection === 'stt'
              ? 'bg-indigo-600 text-white border-indigo-500'
              : 'echo-surface-elevated border-[var(--border-subtle)] hover:border-indigo-500/50'
          }`}
        >
          {t.localModels.tabStt}
        </button>
        <button
          type="button"
          onClick={() => setActiveSection('llm')}
          className={`px-3.5 py-2 rounded-lg text-xs font-medium border transition ${
            activeSection === 'llm'
              ? 'bg-indigo-600 text-white border-indigo-500'
              : 'echo-surface-elevated border-[var(--border-subtle)] hover:border-indigo-500/50'
          }`}
        >
          {t.localModels.tabLlmHardware}
        </button>
      </div>

      {activeSection === 'llm' ? (
        <OfflineLlmPanel
          settings={settings}
          sttModels={models}
          t={t}
          onUpdateSettings={onUpdateSettings}
          onError={setErrorMsg}
        />
      ) : (
        <>
          {/* Whisper.cpp GGML Model Catalog */}
      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <HardDrive className="w-4 h-4 text-indigo-400" />
            <h2 className="font-semibold">{t.localModels.catalogTitle}</h2>
          </div>
          <span className="text-xs echo-text-muted">{t.localModels.catalogSource}</span>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-4">
          {models.map((m) => {
            const selected = settings.local_stt.model_id === m.id;
            const prog = progressById[m.id];
            const isDownloading = prog?.status === 'downloading';
            const totalBytes = prog?.total_bytes ?? m.size_bytes;
            const pct =
              prog && totalBytes > 0
                ? Math.min(100, Math.round((prog.downloaded_bytes / totalBytes) * 100))
                : 0;

            return (
              <div
                key={m.id}
                className={`p-4 rounded-xl border space-y-3 transition ${
                  selected
                    ? 'bg-indigo-600/15 border-indigo-500/60'
                    : 'echo-surface-elevated border-[var(--border-subtle)]'
                }`}
              >
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="font-semibold text-sm flex items-center gap-1.5">
                      <span>{m.display_name}</span>
                    </div>
                    <div className="text-[11px] echo-text-muted font-mono">{m.filename}</div>
                  </div>
                  {m.recommended && (
                    <span className="text-[10px] px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-300 border border-emerald-500/30 flex items-center gap-1 shrink-0">
                      <Sparkles className="w-3 h-3" />
                      {t.localModels.recommendedBadge}
                    </span>
                  )}
                </div>

                <div className="grid grid-cols-3 gap-2 text-[11px] echo-text-muted">
                  <div>
                    <div className="opacity-70">{t.localModels.sizeLabel}</div>
                    <div className="font-medium text-[var(--text-primary)]">
                      {formatBytes(m.size_bytes)}
                    </div>
                  </div>
                  <div>
                    <div className="opacity-70">{t.localModels.ramLabel}</div>
                    <div className="font-medium text-[var(--text-primary)]">
                      {m.ram_required_mb} MB
                    </div>
                  </div>
                  <div>
                    <div className="opacity-70">{t.localModels.licenseLabel}</div>
                    <div className="font-medium text-[var(--text-primary)]">{m.license}</div>
                  </div>
                </div>

                <div className="text-[11px] echo-text-muted">
                  {t.localModels.languagesLabel}:{' '}
                  <span className="text-[var(--text-primary)] uppercase">
                    {m.languages.join(', ')}
                  </span>
                </div>

                {prog && (prog.status === 'downloading' || prog.status === 'paused') && (
                  <div className="space-y-1">
                    <div className="flex justify-between text-[11px] echo-text-muted">
                      <span>
                        {prog.status === 'paused'
                          ? t.localModels.pausedStatus
                          : t.localModels.downloadingStatus}
                      </span>
                      <span>
                        {formatBytes(prog.downloaded_bytes)} / {formatBytes(totalBytes)} ({pct}%)
                      </span>
                    </div>
                    <div className="h-1.5 w-full rounded-full bg-black/30 overflow-hidden">
                      <div
                        className="h-full bg-indigo-500 transition-all"
                        style={{ width: `${pct}%` }}
                      />
                    </div>
                  </div>
                )}

                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <button
                    type="button"
                    onClick={() => updateLocalStt({ model_id: m.id })}
                    className={`px-2.5 py-1.5 rounded-lg text-xs font-medium border ${
                      selected
                        ? 'bg-indigo-600 text-white border-indigo-500'
                        : 'echo-surface border-[var(--border-subtle)] hover:border-indigo-500/50'
                    }`}
                  >
                    {selected ? t.localModels.activeModel : t.localModels.selectModel}
                  </button>

                  {!m.installed && !isDownloading && (
                    <button
                      type="button"
                      onClick={() => handleDownload(m.id)}
                      className="px-2.5 py-1.5 rounded-lg bg-indigo-600/20 hover:bg-indigo-600/30 text-indigo-300 border border-indigo-500/30 text-xs font-medium flex items-center gap-1"
                    >
                      <Download className="w-3.5 h-3.5" />
                      {t.localModels.download}
                    </button>
                  )}

                  {isDownloading && (
                    <>
                      <button
                        type="button"
                        onClick={() => handlePauseOrCancelDownload(m.id, 'paused')}
                        className="px-2.5 py-1.5 rounded-lg bg-amber-500/15 text-amber-300 border border-amber-500/30 text-xs flex items-center gap-1"
                      >
                        <Pause className="w-3.5 h-3.5" />
                        {t.localModels.pause}
                      </button>
                      <button
                        type="button"
                        onClick={() => handlePauseOrCancelDownload(m.id, 'cancelled')}
                        className="px-2.5 py-1.5 rounded-lg bg-rose-500/15 text-rose-300 border border-rose-500/30 text-xs flex items-center gap-1"
                      >
                        <X className="w-3.5 h-3.5" />
                        {t.common.cancel}
                      </button>
                    </>
                  )}

                  {m.installed && (
                    <>
                      <span className="text-[11px] text-emerald-400 flex items-center gap-1">
                        <CheckCircle2 className="w-3.5 h-3.5" />
                        {t.localModels.installed}
                      </span>
                      <button
                        type="button"
                        onClick={() => handleDeleteModel(m.id)}
                        className="ml-auto px-2 py-1.5 rounded-lg bg-rose-500/10 hover:bg-rose-500/20 text-rose-300 border border-rose-500/30 text-xs flex items-center gap-1"
                        title={t.common.delete}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                        {t.common.delete}
                      </button>
                    </>
                  )}
                </div>
              </div>
            );
          })}
        </div>

        {/* Import Local GGML .bin File */}
        <form
          onSubmit={handleImportModel}
          className="pt-3 border-t border-[var(--border-subtle)] flex flex-wrap items-end gap-3"
        >
          <label className="flex-1 min-w-[240px] space-y-1">
            <span className="text-xs echo-text-muted flex items-center gap-1.5">
              <FolderInput className="w-3.5 h-3.5 text-indigo-400" />
              {t.localModels.importLabel}
            </span>
            <input
              type="text"
              value={importPath}
              onChange={(e) => setImportPath(e.target.value)}
              placeholder={t.localModels.importPlaceholder}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm font-mono"
            />
          </label>
          <button
            type="submit"
            className="px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-sm font-medium"
          >
            {t.localModels.importButton}
          </button>
        </form>
      </section>

      {/* Local STT Backend & Hybrid Context Settings */}
      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Cpu className="w-4 h-4 text-indigo-400" />
            <h2 className="font-semibold">{t.localModels.backendTitle}</h2>
          </div>
          <button
            type="button"
            onClick={handleTestStt}
            disabled={testing}
            className="px-3 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-medium flex items-center gap-1.5 disabled:opacity-50"
          >
            <Wifi className="w-3.5 h-3.5" />
            {testing ? t.common.loading : t.localModels.testBackend}
          </button>
        </div>

        {sttStatus && (
          <div
            className={`p-3 rounded-lg border text-xs flex items-center justify-between gap-2 ${
              sttStatus.ok
                ? 'bg-emerald-500/10 border-emerald-500/30 text-emerald-200'
                : 'bg-rose-500/10 border-rose-500/30 text-rose-200'
            }`}
          >
            <span>{sttStatus.message}</span>
            {sttStatus.latency_ms !== null && (
              <span className="font-mono">{sttStatus.latency_ms} ms</span>
            )}
          </div>
        )}

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.localModels.backendKind}</span>
            <select
              value={settings.local_stt.backend}
              onChange={(e) =>
                updateLocalStt({ backend: e.target.value as LocalSttBackendKind })
              }
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="whisper_server">{t.providers.sttWhisperServer}</option>
              <option value="whisper_cli">{t.providers.sttWhisperCli}</option>
            </select>
          </label>

          {settings.local_stt.backend === 'whisper_server' ? (
            <label className="space-y-1 md:col-span-2">
              <span className="text-xs echo-text-muted">{t.localModels.serverUrl}</span>
              <input
                type="text"
                value={settings.local_stt.server_url ?? ''}
                onChange={(e) => updateLocalStt({ server_url: e.target.value || null })}
                placeholder={DEFAULT_LOCAL_STT_SETTINGS.server_url ?? 'http://127.0.0.1:8178'}
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm font-mono"
              />
              {serverUrlInvalid && (
                <span className="text-[11px] text-rose-300 flex items-center gap-1">
                  <AlertTriangle className="w-3 h-3" />
                  {t.localModels.loopbackOnlyError}
                </span>
              )}
            </label>
          ) : (
            <label className="space-y-1 md:col-span-2">
              <span className="text-xs echo-text-muted">{t.localModels.cliPath}</span>
              <input
                type="text"
                value={settings.local_stt.cli_path ?? ''}
                onChange={(e) => updateLocalStt({ cli_path: e.target.value || null })}
                placeholder={getWhisperCliPlaceholder()}
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm font-mono"
              />
            </label>
          )}

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.localModels.sttLanguage}</span>
            <select
              value={settings.local_stt.language}
              onChange={(e) => updateLocalStt({ language: e.target.value })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="auto">Auto</option>
              <option value="en">English (en)</option>
              <option value="uk">Ukrainian (uk)</option>
              <option value="ru">Russian (ru)</option>
            </select>
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.localModels.threads}</span>
            <input
              type="number"
              min={1}
              max={32}
              value={settings.local_stt.threads}
              onChange={(e) =>
                updateLocalStt({
                  threads: Math.max(1, Math.min(32, Number(e.target.value) || 1)),
                })
              }
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            />
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.localModels.questionDebounceMs}</span>
            <input
              type="number"
              min={100}
              max={5000}
              step={50}
              value={settings.local_stt.question_debounce_ms}
              onChange={(e) =>
                updateLocalStt({
                  question_debounce_ms: Math.max(
                    100,
                    Math.min(
                      5000,
                      Number(e.target.value) || DEFAULT_LOCAL_STT_SETTINGS.question_debounce_ms
                    )
                  ),
                })
              }
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            />
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.localModels.contextWindowTurns}</span>
            <input
              type="number"
              min={1}
              max={24}
              value={settings.local_stt.context_window_turns}
              onChange={(e) =>
                updateLocalStt({
                  context_window_turns: Math.max(
                    1,
                    Math.min(
                      24,
                      Number(e.target.value) || DEFAULT_LOCAL_STT_SETTINGS.context_window_turns
                    )
                  ),
                })
              }
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            />
          </label>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4 pt-2">
          <label className="flex items-center justify-between p-3 rounded-lg echo-surface-elevated border cursor-pointer">
            <div>
              <div className="text-sm font-medium">{t.localModels.useGpu}</div>
              <div className="text-xs echo-text-muted">{t.localModels.useGpuDesc}</div>
            </div>
            <input
              type="checkbox"
              checked={settings.local_stt.use_gpu}
              onChange={(e) => updateLocalStt({ use_gpu: e.target.checked })}
              className="w-4 h-4 accent-indigo-500"
            />
          </label>

          <label className="flex items-center justify-between p-3 rounded-lg echo-surface-elevated border cursor-pointer">
            <div className="pr-3">
              <div className="text-sm font-medium flex items-center gap-1.5">
                <Shield className="w-3.5 h-3.5 text-emerald-400" />
                {t.localModels.hybridSendImages}
              </div>
              <div className="text-xs echo-text-muted">{t.localModels.hybridSendImagesDesc}</div>
            </div>
            <input
              type="checkbox"
              checked={settings.local_stt.hybrid_send_images}
              onChange={(e) => updateLocalStt({ hybrid_send_images: e.target.checked })}
              className="w-4 h-4 accent-indigo-500"
            />
          </label>
        </div>
      </section>

      {/* VAD Tuning Controls */}
      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Sliders className="w-4 h-4 text-violet-400" />
            <h2 className="font-semibold">{t.localModels.vadTitle}</h2>
          </div>
          <button
            type="button"
            onClick={() => updateVad(DEFAULT_VAD_SETTINGS)}
            className="px-3 py-1.5 rounded-lg echo-surface-elevated border text-xs font-medium hover:border-indigo-500/50"
          >
            {t.localModels.resetVad}
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
          <label className="space-y-1.5">
            <div className="flex justify-between text-xs">
              <span className="echo-text-muted">{t.localModels.vadSensitivity}</span>
              <span className="font-mono">{settings.vad.sensitivity.toFixed(2)}</span>
            </div>
            <input
              type="range"
              min={0}
              max={1}
              step={0.05}
              value={settings.vad.sensitivity}
              onChange={(e) => updateVad({ sensitivity: Number(e.target.value) })}
              className="w-full accent-indigo-500"
            />
          </label>

          <label className="space-y-1.5">
            <div className="flex justify-between text-xs">
              <span className="echo-text-muted">{t.localModels.vadSpeechThreshold}</span>
              <span className="font-mono">{settings.vad.speech_threshold.toFixed(3)}</span>
            </div>
            <input
              type="range"
              min={0.001}
              max={0.2}
              step={0.005}
              value={settings.vad.speech_threshold}
              onChange={(e) => updateVad({ speech_threshold: Number(e.target.value) })}
              className="w-full accent-indigo-500"
            />
          </label>

          <label className="space-y-1.5">
            <div className="flex justify-between text-xs">
              <span className="echo-text-muted">{t.localModels.vadSilenceDuration}</span>
              <span className="font-mono">{settings.vad.silence_duration_ms} ms</span>
            </div>
            <input
              type="range"
              min={150}
              max={3000}
              step={50}
              value={settings.vad.silence_duration_ms}
              onChange={(e) => updateVad({ silence_duration_ms: Number(e.target.value) })}
              className="w-full accent-indigo-500"
            />
          </label>

          <label className="space-y-1.5">
            <div className="flex justify-between text-xs">
              <span className="echo-text-muted">{t.localModels.vadPreRoll}</span>
              <span className="font-mono">{settings.vad.pre_roll_ms} ms</span>
            </div>
            <input
              type="range"
              min={0}
              max={1500}
              step={50}
              value={settings.vad.pre_roll_ms}
              onChange={(e) => updateVad({ pre_roll_ms: Number(e.target.value) })}
              className="w-full accent-indigo-500"
            />
          </label>

          <label className="space-y-1.5">
            <div className="flex justify-between text-xs">
              <span className="echo-text-muted">{t.localModels.vadPostRoll}</span>
              <span className="font-mono">{settings.vad.post_roll_ms} ms</span>
            </div>
            <input
              type="range"
              min={0}
              max={1500}
              step={50}
              value={settings.vad.post_roll_ms}
              onChange={(e) => updateVad({ post_roll_ms: Number(e.target.value) })}
              className="w-full accent-indigo-500"
            />
          </label>

          <label className="space-y-1.5">
            <div className="flex justify-between text-xs">
              <span className="echo-text-muted">{t.localModels.vadMaxUtterance}</span>
              <span className="font-mono">{settings.vad.max_utterance_ms} ms</span>
            </div>
            <input
              type="range"
              min={2000}
              max={60000}
              step={1000}
              value={settings.vad.max_utterance_ms}
              onChange={(e) => updateVad({ max_utterance_ms: Number(e.target.value) })}
              className="w-full accent-indigo-500"
            />
          </label>
        </div>
      </section>
        </>
      )}
    </div>
  );
};
