import React, { useEffect, useMemo, useRef, useState } from 'react';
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
  ShieldCheck,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react';
import type { TranslationDict } from '../i18n';
import { echoApi } from '../lib/tauri';
import type {
  AppSettings,
  HardwareProfile,
  LocalLlmModelEntry,
  LocalSttModel,
  MemoryBudgetCheck,
  ModelDownloadProgress,
  ModelDownloadStatus,
  PerformancePreset,
} from '../types/echo';

interface OfflineLlmPanelProps {
  settings: AppSettings;
  sttModels: LocalSttModel[];
  t: TranslationDict;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onError: (message: string | null) => void;
}

const PRESETS: PerformancePreset[] = ['eco', 'balanced', 'performance', 'custom'];

function formatBytes(bytes: number): string {
  if (bytes >= 1_000_000_000) {
    return `${(bytes / 1_000_000_000).toFixed(2)} GB`;
  }
  if (bytes >= 1_000_000) {
    return `${(bytes / 1_000_000).toFixed(1)} MB`;
  }
  return `${Math.round(bytes / 1000)} KB`;
}

function formatMb(mb: number): string {
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${mb} MB`;
}

export const OfflineLlmPanel: React.FC<OfflineLlmPanelProps> = ({
  settings,
  sttModels,
  t,
  onUpdateSettings,
  onError,
}) => {
  const [hardware, setHardware] = useState<HardwareProfile | null>(null);
  const [llmModels, setLlmModels] = useState<LocalLlmModelEntry[]>([]);
  const [budget, setBudget] = useState<MemoryBudgetCheck | null>(null);
  const [loading, setLoading] = useState(true);
  const [progressById, setProgressById] = useState<Record<string, ModelDownloadProgress>>({});
  const [importPath, setImportPath] = useState('');
  const cancelIntentRef = useRef<Record<string, 'paused' | 'cancelled'>>({});

  const loadOfflineState = async () => {
    setLoading(true);
    try {
      const [hw, models] = await Promise.all([
        echoApi.getHardwareProfile(),
        echoApi.listLocalLlmModels(),
      ]);
      setHardware(hw);
      setLlmModels(models);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadOfflineState().catch(() => undefined);
  }, []);

  const selectedWhisperRamMb = useMemo(() => {
    const match = sttModels.find((m) => m.id === settings.local_stt.model_id);
    return match?.ram_required_mb ?? 1400;
  }, [sttModels, settings.local_stt.model_id]);

  const selectedLlmRamMb = useMemo(() => {
    const activeId = settings.offline_settings.active_llm_model_id;
    const match =
      (activeId ? llmModels.find((m) => m.id === activeId) : undefined) ??
      llmModels.find((m) => m.recommended) ??
      llmModels[0];
    return match?.ram_required_mb ?? 4200;
  }, [llmModels, settings.offline_settings.active_llm_model_id]);

  const kvCacheMb = useMemo(() => {
    const ctx = settings.offline_settings.context_length ?? 4096;
    return Math.max(256, Math.round((ctx / 4096) * 512));
  }, [settings.offline_settings.context_length]);

  useEffect(() => {
    echoApi
      .checkOfflineMemoryBudget(
        selectedWhisperRamMb,
        selectedLlmRamMb,
        kvCacheMb,
        settings.offline_settings.performance_preset
      )
      .then(setBudget)
      .catch(() => undefined);
  }, [
    selectedWhisperRamMb,
    selectedLlmRamMb,
    kvCacheMb,
    settings.offline_settings.performance_preset,
  ]);

  const updateOfflineSettings = async (
    patch: Partial<AppSettings['offline_settings']>
  ) => {
    await onUpdateSettings({
      ...settings,
      offline_settings: { ...settings.offline_settings, ...patch },
    });
  };

  const handleDownloadLlm = async (modelId: string) => {
    onError(null);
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
      const updated = await echoApi.downloadLocalLlmModel(modelId, (prog) => {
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
      setLlmModels((prev) => prev.map((m) => (m.id === updated.id ? updated : m)));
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
      onError(msg);
    }
  };

  const handlePauseOrCancelLlm = async (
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
      await echoApi.cancelLocalLlmDownload(modelId);
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleDeleteLlm = async (modelId: string) => {
    onError(null);
    delete cancelIntentRef.current[modelId];
    try {
      await echoApi.deleteLocalLlmModel(modelId);
      setLlmModels((prev) =>
        prev
          .filter((m) => !(m.id === modelId && m.source === 'imported'))
          .map((m) =>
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
      onError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleImportGguf = async (e: React.FormEvent) => {
    e.preventDefault();
    onError(null);
    if (!importPath.trim()) return;
    try {
      const imported = await echoApi.importLocalGgufModel(importPath.trim());
      setLlmModels((prev) => {
        const exists = prev.some((m) => m.id === imported.id);
        return exists ? prev.map((m) => (m.id === imported.id ? imported : m)) : [...prev, imported];
      });
      setImportPath('');
      await updateOfflineSettings({ active_llm_model_id: imported.id });
    } catch (err) {
      onError(err instanceof Error ? err.message : String(err));
    }
  };

  const budgetBarClass =
    budget?.severity === 'critical'
      ? 'bg-rose-500'
      : budget?.severity === 'warning'
        ? 'bg-amber-500'
        : 'bg-emerald-500';
  const budgetBadgeClass =
    budget?.severity === 'critical'
      ? 'bg-rose-500/15 text-rose-300 border-rose-500/30'
      : budget?.severity === 'warning'
        ? 'bg-amber-500/15 text-amber-300 border-amber-500/30'
        : 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30';
  const budgetBadgeLabel =
    budget?.severity === 'critical'
      ? t.localModels.budgetCritical
      : budget?.severity === 'warning'
        ? t.localModels.budgetWarning
        : t.localModels.budgetOk;

  return (
    <div className="space-y-6">
      {/* Hardware & AMD/Vulkan UMA Budget Card */}
      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Cpu className="w-4 h-4 text-indigo-400" />
            <h2 className="font-semibold">{t.localModels.hardwareTitle}</h2>
          </div>
          <button
            type="button"
            onClick={() => loadOfflineState().catch(() => undefined)}
            disabled={loading}
            className="px-3 py-1.5 rounded-lg echo-surface-elevated border text-xs font-medium flex items-center gap-1.5 hover:border-indigo-500/50 disabled:opacity-50"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? 'animate-spin' : ''}`} />
            {t.common.refresh}
          </button>
        </div>

        {hardware && (
          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            <div className="p-3 rounded-xl echo-surface-elevated border space-y-1">
              <div className="text-[11px] echo-text-muted">{t.localModels.cpuLabel}</div>
              <div className="text-sm font-medium truncate">{hardware.cpu_brand}</div>
              <div className="text-xs echo-text-muted">
                {hardware.physical_cores}C / {hardware.logical_cores}T · {hardware.os_name}
              </div>
            </div>

            <div className="p-3 rounded-xl echo-surface-elevated border space-y-1">
              <div className="text-[11px] echo-text-muted">{t.localModels.systemRamLabel}</div>
              <div className="text-sm font-medium">
                {formatMb(hardware.available_ram_mb)} free / {formatMb(hardware.total_ram_mb)}
              </div>
              <div className="text-xs echo-text-muted">
                {hardware.recommended_llm_quant} · {hardware.recommended_whisper_model}
              </div>
            </div>

            <div className="p-3 rounded-xl echo-surface-elevated border space-y-1.5">
              <div className="flex items-center justify-between">
                <span className="text-[11px] echo-text-muted">{t.localModels.vulkanLabel}</span>
                <span
                  className={`text-[10px] px-2 py-0.5 rounded-full border ${
                    hardware.vulkan_available
                      ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
                      : 'bg-slate-500/15 text-slate-300 border-slate-500/30'
                  }`}
                >
                  {hardware.vulkan_available
                    ? t.localModels.vulkanAvailable
                    : t.localModels.vulkanUnavailable}
                </span>
              </div>
              {hardware.vulkan_devices.length > 0 ? (
                <div className="space-y-1">
                  {hardware.vulkan_devices.slice(0, 2).map((dev) => (
                    <div key={dev.name} className="text-xs flex flex-wrap items-center gap-1.5">
                      <span className="font-medium truncate">{dev.name}</span>
                      {dev.is_uma_apu && (
                        <span className="text-[10px] px-1.5 py-0.5 rounded bg-indigo-500/15 text-indigo-300 border border-indigo-500/30">
                          {t.localModels.umaApuBadge}
                        </span>
                      )}
                      {dev.is_amd_radeon_780m && (
                        <span className="text-[10px] px-1.5 py-0.5 rounded bg-violet-500/15 text-violet-300 border border-violet-500/30">
                          {t.localModels.radeon780mBadge}
                        </span>
                      )}
                    </div>
                  ))}
                </div>
              ) : (
                <div className="text-xs echo-text-muted">{t.localModels.vulkanUnavailable}</div>
              )}
            </div>
          </div>
        )}

        {/* Preset Selector */}
        <div className="space-y-2">
          <div className="text-xs echo-text-muted">{t.localModels.presetLabel}</div>
          <div className="grid grid-cols-2 md:grid-cols-4 gap-2">
            {PRESETS.map((preset) => {
              const active = settings.offline_settings.performance_preset === preset;
              return (
                <button
                  key={preset}
                  type="button"
                  onClick={() => updateOfflineSettings({ performance_preset: preset })}
                  className={`px-3 py-2 rounded-lg border text-xs font-medium text-left transition ${
                    active
                      ? 'bg-indigo-600/20 border-indigo-500 text-[var(--text-primary)]'
                      : 'echo-surface-elevated border-[var(--border-subtle)] hover:border-indigo-500/40'
                  }`}
                >
                  {t.localModels.presets[preset]}
                </button>
              );
            })}
          </div>
        </div>

        {/* Live MemoryBudgetCheck Bar */}
        {budget && (
          <div className="p-3.5 rounded-xl echo-surface-elevated border space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <div className="flex items-center gap-2">
                <span className="font-semibold">{t.localModels.budgetLabel}</span>
                <span className={`text-[10px] px-2 py-0.5 rounded-full border ${budgetBadgeClass}`}>
                  {budgetBadgeLabel}
                </span>
              </div>
              <span className="font-mono echo-text-muted">
                {formatMb(budget.total_ai_mb)} / {formatMb(budget.budget_limit_mb)} (
                {budget.utilization_pct.toFixed(1)}% RAM)
              </span>
            </div>
            <div className="h-2 w-full rounded-full bg-black/30 overflow-hidden">
              <div
                className={`h-full transition-all ${budgetBarClass}`}
                style={{
                  width: `${Math.min(
                    100,
                    budget.budget_limit_mb > 0
                      ? Math.round((budget.total_ai_mb / budget.budget_limit_mb) * 100)
                      : 100
                  )}%`,
                }}
              />
            </div>
            <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] echo-text-muted">
              <span>
                Whisper: {formatMb(budget.whisper_ram_mb)} + LLM: {formatMb(budget.llm_ram_mb)} +
                KV: {formatMb(budget.kv_cache_mb)}
              </span>
              <span className="flex items-center gap-1">
                {budget.severity !== 'ok' && (
                  <AlertTriangle className="w-3 h-3 text-amber-400 shrink-0" />
                )}
                {budget.message}
              </span>
            </div>
          </div>
        )}

        {hardware && hardware.advisory_notes.length > 0 && (
          <div className="space-y-1">
            {hardware.advisory_notes.map((note) => (
              <div key={note} className="text-xs text-emerald-300 flex items-center gap-1.5">
                <Shield className="w-3.5 h-3.5 shrink-0" />
                <span>{note}</span>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* Offline LLM Models (GGUF) */}
      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <HardDrive className="w-4 h-4 text-emerald-400" />
            <h2 className="font-semibold">{t.localModels.llmCatalogTitle}</h2>
          </div>
          <span className="text-xs echo-text-muted">{t.localModels.llmCatalogSource}</span>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {llmModels.map((m) => {
            const selected = settings.offline_settings.active_llm_model_id === m.id;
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
                  <div className="min-w-0">
                    <div className="font-semibold text-sm">{m.display_name}</div>
                    <div className="text-[11px] echo-text-muted font-mono truncate">
                      {m.filename}
                    </div>
                  </div>
                  {m.recommended && (
                    <span className="text-[10px] px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-300 border border-emerald-500/30 flex items-center gap-1 shrink-0">
                      <Sparkles className="w-3 h-3" />
                      {t.localModels.recommendedBadge}
                    </span>
                  )}
                </div>

                <div className="grid grid-cols-4 gap-2 text-[11px] echo-text-muted">
                  <div>
                    <div className="opacity-70">{t.localModels.paramsLabel}</div>
                    <div className="font-medium text-[var(--text-primary)]">{m.parameter_size}</div>
                  </div>
                  <div>
                    <div className="opacity-70">{t.localModels.quantLabel}</div>
                    <div className="font-medium text-[var(--text-primary)]">{m.quantization}</div>
                  </div>
                  <div>
                    <div className="opacity-70">{t.localModels.sizeLabel}</div>
                    <div className="font-medium text-[var(--text-primary)]">
                      {formatBytes(m.size_bytes)}
                    </div>
                  </div>
                  <div>
                    <div className="opacity-70">{t.localModels.ramLabel}</div>
                    <div className="font-medium text-[var(--text-primary)]">
                      {formatMb(m.ram_required_mb)}
                    </div>
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-1.5 text-[10px]">
                  <span className="px-2 py-0.5 rounded-full echo-surface border echo-text-muted">
                    {t.localModels.licenseLabel}: {m.license}
                  </span>
                  <span
                    className={`px-2 py-0.5 rounded-full border flex items-center gap-1 ${
                      m.sha256
                        ? 'bg-emerald-500/10 text-emerald-300 border-emerald-500/30'
                        : 'echo-surface echo-text-muted'
                    }`}
                  >
                    <ShieldCheck className="w-3 h-3" />
                    {m.sha256 ? t.localModels.sha256Verified : t.localModels.sha256Unpinned}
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
                    onClick={() => updateOfflineSettings({ active_llm_model_id: m.id })}
                    className={`px-2.5 py-1.5 rounded-lg text-xs font-medium border ${
                      selected
                        ? 'bg-indigo-600 text-white border-indigo-500'
                        : 'echo-surface border-[var(--border-subtle)] hover:border-indigo-500/50'
                    }`}
                  >
                    {selected ? t.localModels.activeLlmModel : t.localModels.selectLlmModel}
                  </button>

                  {!m.installed && !isDownloading && m.download_url && (
                    <button
                      type="button"
                      onClick={() => handleDownloadLlm(m.id)}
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
                        onClick={() => handlePauseOrCancelLlm(m.id, 'paused')}
                        className="px-2.5 py-1.5 rounded-lg bg-amber-500/15 text-amber-300 border border-amber-500/30 text-xs flex items-center gap-1"
                      >
                        <Pause className="w-3.5 h-3.5" />
                        {t.localModels.pause}
                      </button>
                      <button
                        type="button"
                        onClick={() => handlePauseOrCancelLlm(m.id, 'cancelled')}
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
                        onClick={() => handleDeleteLlm(m.id)}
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

        {/* Import Local .gguf File */}
        <form
          onSubmit={handleImportGguf}
          className="pt-3 border-t border-[var(--border-subtle)] flex flex-wrap items-end gap-3"
        >
          <label className="flex-1 min-w-[240px] space-y-1">
            <span className="text-xs echo-text-muted flex items-center gap-1.5">
              <FolderInput className="w-3.5 h-3.5 text-emerald-400" />
              {t.localModels.importGgufLabel}
            </span>
            <input
              type="text"
              value={importPath}
              onChange={(e) => setImportPath(e.target.value)}
              placeholder={t.localModels.importGgufPlaceholder}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm font-mono"
            />
          </label>
          <button
            type="submit"
            className="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-sm font-medium"
          >
            {t.localModels.importGgufButton}
          </button>
        </form>
      </section>
    </div>
  );
};
