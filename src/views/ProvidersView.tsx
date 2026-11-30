import React, { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  Cloud,
  Cpu,
  Eye,
  KeyRound,
  Layers,
  Mic,
  Plus,
  RefreshCw,
  Server,
  Shield,
  ShieldAlert,
  Trash2,
  Wifi,
  Zap,
} from 'lucide-react';
import type { TranslationDict } from '../i18n';
import {
  canUseLocalFreePricing,
  defaultBaseUrlForLocalKind,
  defaultCapabilitiesForKind,
  defaultPricingForKind,
  echoApi,
  isLocalProviderKind,
  isPaidPricingTier,
  isProviderBlockedByFreeOnly,
} from '../lib/tauri';
import type {
  AppSettings,
  DiscoveredModel,
  LocalLlmEngineStatus,
  LocalSttBackendKind,
  PricingTier,
  ProcessingMode,
  ProviderCapabilities,
  ProviderConfig,
  ProviderHealth,
  ProviderKind,
  ProviderSummary,
} from '../types/echo';

interface ProvidersViewProps {
  settings: AppSettings;
  providers: ProviderSummary[];
  t: TranslationDict;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onProvidersChanged: (next: ProviderSummary[]) => void;
}

const PROVIDER_KINDS: ProviderKind[] = [
  'gemini',
  'open_ai',
  'anthropic',
  'open_router',
  'groq',
  'deep_seek',
  'open_ai_compatible',
  'ollama',
  'lm_studio',
  'llama_cpp_server',
];

const PRICING_TIERS: PricingTier[] = [
  'verified_free_tier',
  'potentially_paid',
  'unknown_pricing',
  'local_free',
];

function defaultModelForKind(kind: ProviderKind): string {
  switch (kind) {
    case 'gemini':
      return 'gemini-3.8-flash';
    case 'open_ai':
      return 'gpt-4o-mini';
    case 'anthropic':
      return 'claude-3-5-haiku-latest';
    case 'open_router':
      return 'meta-llama/llama-3.3-70b-instruct:free';
    case 'groq':
      return 'llama-3.3-70b-versatile';
    case 'deep_seek':
      return 'deepseek-chat';
    case 'open_ai_compatible':
      return 'gpt-4o-mini';
    case 'ollama':
      return 'llama3.2';
    case 'lm_studio':
      return 'local-model';
    case 'llama_cpp_server':
      return 'default';
  }
}

function createEmptyConfig(kind: ProviderKind = 'open_ai'): ProviderConfig {
  const id = `provider-${Date.now()}`;
  return {
    id,
    name: '',
    kind,
    enabled: true,
    base_url: kind === 'open_ai_compatible' ? 'https://api.example.com/v1' : null,
    default_model: defaultModelForKind(kind),
    live_model: kind === 'gemini' ? 'gemini-3.8-live' : null,
    pricing_tier: defaultPricingForKind(kind),
    paid_consent_acknowledged: false,
    timeout_secs: 30,
    temperature: 0.4,
    max_output_tokens: 2048,
    secret_key_id: `provider_${id}`,
  };
}

export const CapabilityBadges: React.FC<{
  capabilities: ProviderCapabilities;
  t: TranslationDict;
}> = ({ capabilities, t }) => {
  const items: { active: boolean; label: string }[] = [
    { active: capabilities.native_audio, label: t.providers.capNativeAudio },
    { active: capabilities.text_output, label: t.providers.capText },
    { active: capabilities.vision, label: t.providers.capVision },
    { active: capabilities.streaming, label: t.providers.capStreaming },
    { active: capabilities.function_calling, label: t.providers.capTools },
    { active: capabilities.local_inference, label: t.providers.capLocal },
    { active: capabilities.model_discovery, label: t.providers.capDiscovery },
  ];

  return (
    <div className="flex flex-wrap gap-1.5">
      {items
        .filter((i) => i.active)
        .map((i) => (
          <span
            key={i.label}
            className="text-[11px] px-2 py-0.5 rounded-full bg-indigo-500/15 text-indigo-300 border border-indigo-500/30"
          >
            {i.label}
          </span>
        ))}
      {capabilities.max_context_tokens ? (
        <span className="text-[11px] px-2 py-0.5 rounded-full echo-surface-elevated border echo-text-muted">
          {Math.round(capabilities.max_context_tokens / 1000)}k ctx
        </span>
      ) : null}
    </div>
  );
};

export const ProvidersView: React.FC<ProvidersViewProps> = ({
  settings,
  providers,
  t,
  onUpdateSettings,
  onProvidersChanged,
}) => {
  const [selectedId, setSelectedId] = useState<string>(
    providers[0]?.config.id ?? 'default-gemini'
  );
  const [draft, setDraft] = useState<ProviderConfig>(() =>
    providers[0] ? structuredClone(providers[0].config) : createEmptyConfig('gemini')
  );
  const [isCreating, setIsCreating] = useState(false);
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [healthById, setHealthById] = useState<Record<string, ProviderHealth>>({});
  const [discoveredById, setDiscoveredById] = useState<Record<string, DiscoveredModel[]>>({});
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [localEngines, setLocalEngines] = useState<LocalLlmEngineStatus[]>([]);
  const [scanningEngines, setScanningEngines] = useState(false);

  const scanLocalEngines = async () => {
    setScanningEngines(true);
    try {
      const detected = await echoApi.detectLocalLlmEngines();
      setLocalEngines(detected);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setScanningEngines(false);
    }
  };

  useEffect(() => {
    scanLocalEngines().catch(() => undefined);
  }, []);

  const selectedSummary = useMemo(
    () => providers.find((p) => p.config.id === selectedId) ?? null,
    [providers, selectedId]
  );

  const activeLlmProvider = useMemo(
    () =>
      providers.find((p) => p.config.id === settings.active_llm_provider_id) ??
      providers.find((p) => p.config.id === 'default-gemini') ??
      null,
    [providers, settings.active_llm_provider_id]
  );

  const visionProviders = useMemo(
    () => providers.filter((p) => p.config.enabled && p.capabilities.vision),
    [providers]
  );

  const refreshProviders = async () => {
    const list = await echoApi.listProviders();
    onProvidersChanged(list);
    return list;
  };

  const selectProvider = (summary: ProviderSummary) => {
    setIsCreating(false);
    setSelectedId(summary.config.id);
    setDraft(structuredClone(summary.config));
    setApiKeyInput('');
    setErrorMsg(null);
  };

  const startNewProvider = () => {
    const fresh = createEmptyConfig('open_ai');
    setIsCreating(true);
    setSelectedId(fresh.id);
    setDraft(fresh);
    setApiKeyInput('');
    setErrorMsg(null);
  };

  const handleKindChange = (kind: ProviderKind) => {
    setDraft((prev) => ({
      ...prev,
      kind,
      base_url:
        kind === 'open_ai_compatible'
          ? prev.base_url || 'https://api.example.com/v1'
          : isLocalProviderKind(kind)
            ? defaultBaseUrlForLocalKind(kind)
            : null,
      default_model: defaultModelForKind(kind),
      live_model: kind === 'gemini' ? prev.live_model || 'gemini-3.8-live' : null,
      pricing_tier: defaultPricingForKind(kind),
    }));
  };

  const handleSetupLocalEngine = async (engine: LocalLlmEngineStatus) => {
    setErrorMsg(null);
    setBusyAction(`setup-${engine.kind}`);
    try {
      const created = await echoApi.createOfflineProviderPreset(
        engine.kind,
        engine.base_url,
        engine.models[0] ?? null
      );
      await refreshProviders();
      setIsCreating(false);
      setSelectedId(created.id);
      setDraft(structuredClone(created));
      const nextStt =
        settings.active_stt_engine === 'gemini_live'
          ? settings.local_stt.backend
          : settings.active_stt_engine;
      await onUpdateSettings({
        ...settings,
        processing_mode: 'offline',
        active_stt_engine: nextStt,
        active_llm_provider_id: created.id,
      });
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(null);
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    setBusyAction('save');
    try {
      const saved = await echoApi.saveProvider(
        {
          ...draft,
          name: draft.name.trim() || t.providers.kinds[draft.kind],
          base_url: draft.base_url?.trim() ? draft.base_url.trim() : null,
        },
        apiKeyInput.trim() || null
      );
      setApiKeyInput('');
      setIsCreating(false);
      await refreshProviders();
      setSelectedId(saved.config.id);
      setDraft(structuredClone(saved.config));
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(null);
    }
  };

  const handleToggleEnabled = async (summary: ProviderSummary) => {
    setErrorMsg(null);
    setBusyAction(`toggle-${summary.config.id}`);
    try {
      const updated = await echoApi.setProviderEnabled(
        summary.config.id,
        !summary.config.enabled
      );
      await refreshProviders();
      if (selectedId === updated.config.id) {
        setDraft(structuredClone(updated.config));
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(null);
    }
  };

  const handleDelete = async (providerId: string) => {
    setErrorMsg(null);
    setBusyAction(`delete-${providerId}`);
    try {
      await echoApi.deleteProvider(providerId);
      const list = await refreshProviders();
      if (selectedId === providerId && list.length > 0) {
        selectProvider(list[0]);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(null);
    }
  };

  const handleTestConnection = async () => {
    setErrorMsg(null);
    setBusyAction('test');
    try {
      const health = await echoApi.testProviderConnection(
        draft.id,
        apiKeyInput.trim() || null
      );
      setHealthById((prev) => ({ ...prev, [draft.id]: health }));
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(null);
    }
  };

  const handleDiscoverModels = async () => {
    setErrorMsg(null);
    setBusyAction('discover');
    try {
      const models = await echoApi.discoverProviderModels(draft.id);
      setDiscoveredById((prev) => ({ ...prev, [draft.id]: models }));
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(null);
    }
  };

  const handleModeSelect = async (mode: ProcessingMode) => {
    let nextSttEngine = settings.active_stt_engine;
    let nextLlmId = settings.active_llm_provider_id;
    if ((mode === 'hybrid' || mode === 'offline') && nextSttEngine === 'gemini_live') {
      nextSttEngine = settings.local_stt.backend;
    } else if (mode === 'cloud' && nextSttEngine !== 'gemini_live') {
      nextSttEngine = 'gemini_live';
    }
    if (mode === 'offline') {
      const current = providers.find((p) => p.config.id === nextLlmId);
      if (!current || !isLocalProviderKind(current.config.kind)) {
        const firstLocal = providers.find(
          (p) => p.config.enabled && isLocalProviderKind(p.config.kind)
        );
        if (firstLocal) {
          nextLlmId = firstLocal.config.id;
        }
      }
    } else {
      const current = providers.find((p) => p.config.id === nextLlmId);
      if (current && isLocalProviderKind(current.config.kind)) {
        const fallbackCloud =
          providers.find((p) => p.config.id === 'default-gemini') ??
          providers.find((p) => p.config.enabled && !isLocalProviderKind(p.config.kind));
        if (fallbackCloud) {
          nextLlmId = fallbackCloud.config.id;
        }
      }
    }
    await onUpdateSettings({
      ...settings,
      processing_mode: mode,
      active_stt_engine: nextSttEngine,
      active_llm_provider_id: nextLlmId,
    });
  };

  const draftCapabilities =
    !isCreating && selectedSummary
      ? selectedSummary.capabilities
      : defaultCapabilitiesForKind(draft.kind);
  const draftHealth = healthById[draft.id];
  const draftDiscovered = discoveredById[draft.id] ?? [];
  const freeOnlyBlocked = isProviderBlockedByFreeOnly(
    settings.billing_tier,
    draft.pricing_tier
  );

  const modes: {
    id: ProcessingMode;
    title: string;
    desc: string;
    upcoming?: boolean;
  }[] = [
    { id: 'cloud', title: t.providers.modeCloud, desc: t.providers.modeCloudDesc },
    {
      id: 'hybrid',
      title: t.providers.modeHybrid,
      desc: t.providers.modeHybridDesc,
    },
    {
      id: 'offline',
      title: t.providers.modeOffline,
      desc: t.providers.modeOfflineDesc,
    },
  ];

  const selectableLlmProviders = providers.filter((p) =>
    settings.processing_mode === 'offline'
      ? p.config.enabled && isLocalProviderKind(p.config.kind)
      : p.config.enabled && !isLocalProviderKind(p.config.kind)
  );

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-bold">{t.providers.title}</h1>
        <p className="text-sm echo-text-muted">{t.providers.subtitle}</p>
      </div>

      {errorMsg && (
        <div className="px-4 py-2.5 rounded-xl bg-rose-500/15 border border-rose-500/30 text-xs text-rose-300">
          {errorMsg}
        </div>
      )}

      {/* Central Processing Mode Selector */}
      <section className="echo-surface border rounded-xl p-5 space-y-3">
        <div className="flex items-center gap-2">
          <Layers className="w-4 h-4 text-indigo-400" />
          <h2 className="font-semibold">{t.providers.processingMode}</h2>
        </div>
        <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
          {modes.map((m) => {
            const active = settings.processing_mode === m.id;
            return (
              <button
                key={m.id}
                type="button"
                onClick={() => handleModeSelect(m.id)}
                className={`p-4 rounded-xl border text-left transition space-y-1.5 ${
                  active
                    ? 'bg-indigo-600/20 border-indigo-500 text-[var(--text-primary)]'
                    : 'echo-surface-elevated hover:border-indigo-500/40'
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="font-semibold text-sm">{m.title}</span>
                  {m.upcoming && (
                    <span className="text-[10px] px-2 py-0.5 rounded-full bg-amber-500/15 text-amber-300 border border-amber-500/30">
                      {t.providers.upcomingBadge}
                    </span>
                  )}
                </div>
                <p className="text-xs echo-text-muted">{m.desc}</p>
              </button>
            );
          })}
        </div>

        {settings.processing_mode === 'hybrid' && (
          <div className="p-3.5 rounded-xl bg-emerald-500/10 border border-emerald-500/30 text-xs text-emerald-200 flex items-start gap-2.5">
            <Shield className="w-4 h-4 text-emerald-400 shrink-0 mt-0.5" />
            <div className="space-y-1">
              <div className="font-semibold text-emerald-300">{t.providers.hybridPrivacyTitle}</div>
              <p className="text-emerald-200/90">{t.providers.hybridPrivacyBanner}</p>
            </div>
          </div>
        )}

        {settings.processing_mode === 'offline' && (
          <div className="p-3.5 rounded-xl bg-emerald-500/10 border border-emerald-500/30 text-xs text-emerald-200 space-y-3">
            <div className="flex items-start gap-2.5">
              <Shield className="w-4 h-4 text-emerald-400 shrink-0 mt-0.5" />
              <div className="space-y-1">
                <div className="font-semibold text-emerald-300">{t.providers.offlinePrivacyTitle}</div>
                <p className="text-emerald-200/90">{t.providers.offlinePrivacyBanner}</p>
              </div>
            </div>
            <label className="flex items-center justify-between gap-3 pt-2 border-t border-emerald-500/20 cursor-pointer">
              <div>
                <div className="font-medium text-emerald-200">{t.providers.strictOfflineToggle}</div>
                <div className="text-[11px] text-emerald-200/75">{t.providers.strictOfflineDesc}</div>
              </div>
              <input
                type="checkbox"
                checked={settings.offline_settings.strict_offline}
                onChange={(e) =>
                  onUpdateSettings({
                    ...settings,
                    offline_settings: {
                      ...settings.offline_settings,
                      strict_offline: e.target.checked,
                    },
                  })
                }
                className="w-4 h-4 accent-emerald-500"
              />
            </label>
          </div>
        )}
      </section>

      {/* Local Inference Engines (Auto-Detect & 1-Click Setup) */}
      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Server className="w-4 h-4 text-emerald-400" />
            <h2 className="font-semibold">{t.providers.localEnginesTitle}</h2>
          </div>
          <button
            type="button"
            onClick={() => scanLocalEngines().catch(() => undefined)}
            disabled={scanningEngines}
            className="px-3 py-1.5 rounded-lg echo-surface-elevated border text-xs font-medium flex items-center gap-1.5 hover:border-indigo-500/50 disabled:opacity-50"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${scanningEngines ? 'animate-spin' : ''}`} />
            {t.providers.scanLocalEngines}
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
          {localEngines.map((eng) => {
            const badgeClass = eng.reachable
              ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
              : eng.loading
                ? 'bg-amber-500/15 text-amber-300 border-amber-500/30'
                : 'bg-slate-500/15 text-slate-300 border-slate-500/30';
            const badgeText = eng.reachable
              ? t.providers.engineReachable
              : eng.loading
                ? t.providers.engineLoading
                : t.providers.engineUnreachable;

            return (
              <div
                key={`${eng.kind}-${eng.base_url}`}
                className="p-4 rounded-xl echo-surface-elevated border border-[var(--border-subtle)] space-y-3 flex flex-col justify-between"
              >
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-semibold text-sm">{eng.name}</span>
                    <span className={`text-[10px] px-2 py-0.5 rounded-full border ${badgeClass}`}>
                      {badgeText}
                      {eng.latency_ms !== null ? ` · ${eng.latency_ms}ms` : ''}
                    </span>
                  </div>
                  <div className="text-[11px] font-mono echo-text-muted truncate">{eng.base_url}</div>
                  <p className="text-[11px] echo-text-muted">{eng.status_message}</p>
                  {eng.models.length > 0 && (
                    <div className="flex flex-wrap gap-1 pt-1">
                      {eng.models.slice(0, 4).map((m) => (
                        <span
                          key={m}
                          className="text-[10px] px-1.5 py-0.5 rounded bg-indigo-500/15 text-indigo-300 border border-indigo-500/30 font-mono"
                        >
                          {m}
                        </span>
                      ))}
                    </div>
                  )}
                </div>

                <button
                  type="button"
                  onClick={() => handleSetupLocalEngine(eng)}
                  disabled={busyAction === `setup-${eng.kind}`}
                  className="w-full px-3 py-1.5 rounded-lg bg-emerald-600/20 hover:bg-emerald-600/30 text-emerald-300 border border-emerald-500/30 text-xs font-medium flex items-center justify-center gap-1.5 disabled:opacity-50"
                >
                  <Zap className="w-3.5 h-3.5" />
                  {t.providers.setupAndActivate}
                </button>
              </div>
            );
          })}
        </div>
      </section>

      {/* Engine Selectors */}
      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <div className="flex items-center gap-2">
          <Cpu className="w-4 h-4 text-indigo-400" />
          <h2 className="font-semibold">{t.providers.enginesTitle}</h2>
        </div>
        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          <label className="space-y-1">
            <span className="text-xs echo-text-muted flex items-center gap-1.5">
              <Mic className="w-3.5 h-3.5 text-violet-400" />
              {t.providers.sttEngine}
            </span>
            <select
              value={settings.active_stt_engine}
              onChange={(e) => {
                const engine = e.target.value;
                const isLocalBackend =
                  engine === 'whisper_server' ||
                  engine === 'whisper_cli' ||
                  engine === 'whisper_in_process';
                onUpdateSettings({
                  ...settings,
                  active_stt_engine: engine,
                  local_stt: isLocalBackend
                    ? { ...settings.local_stt, backend: engine as LocalSttBackendKind }
                    : settings.local_stt,
                });
              }}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="gemini_live">{t.providers.sttGeminiLive}</option>
              <option value="whisper_server">{t.providers.sttWhisperServer}</option>
              <option value="whisper_cli">{t.providers.sttWhisperCli}</option>
            </select>
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted flex items-center gap-1.5">
              <Cloud className="w-3.5 h-3.5 text-indigo-400" />
              {t.providers.llmProvider}
            </span>
            <select
              value={settings.active_llm_provider_id ?? ''}
              onChange={(e) => {
                const nextId = e.target.value || null;
                onUpdateSettings({
                  ...settings,
                  active_llm_provider_id: nextId,
                });
              }}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              {selectableLlmProviders.map((p) => (
                <option key={p.config.id} value={p.config.id}>
                  {p.config.name} ({p.config.default_model})
                </option>
              ))}
            </select>
            {settings.processing_mode === 'offline' && selectableLlmProviders.length === 0 && (
              <span className="block text-[11px] text-amber-300">
                {t.providers.noLocalProvidersHint}
              </span>
            )}
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted flex items-center gap-1.5">
              <Eye className="w-3.5 h-3.5 text-emerald-400" />
              {t.providers.visionEngine}
            </span>
            <select
              value={settings.processing_mode === 'offline' ? '' : settings.active_vision_provider_id ?? ''}
              disabled={settings.processing_mode === 'offline'}
              onChange={(e) =>
                onUpdateSettings({
                  ...settings,
                  active_vision_provider_id: e.target.value || null,
                })
              }
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm disabled:opacity-50"
            >
              <option value="">{t.providers.noneDisabled}</option>
              {visionProviders.map((p) => (
                <option key={p.config.id} value={p.config.id}>
                  {p.config.name}
                </option>
              ))}
            </select>
          </label>
        </div>

        {settings.processing_mode === 'cloud' &&
          activeLlmProvider &&
          !activeLlmProvider.capabilities.native_audio && (
          <div className="p-3 rounded-lg bg-amber-500/10 border border-amber-500/30 text-xs text-amber-200 flex items-center gap-2">
            <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
            <span>{t.providers.nonNativeAudioHint}</span>
          </div>
        )}
      </section>

      {/* Saved Providers + Add/Edit Panel */}
      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        <div className="echo-surface border rounded-xl p-4 space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="font-semibold text-sm">{t.providers.savedProviders}</h2>
            <button
              type="button"
              onClick={startNewProvider}
              className="px-2.5 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-medium flex items-center gap-1"
            >
              <Plus className="w-3.5 h-3.5" />
              {t.providers.addProvider}
            </button>
          </div>

          <div className="space-y-2">
            {providers.map((summary) => {
              const cfg = summary.config;
              const isSelected = !isCreating && selectedId === cfg.id;
              const blocked = isProviderBlockedByFreeOnly(
                settings.billing_tier,
                cfg.pricing_tier
              );
              return (
                <div
                  key={cfg.id}
                  onClick={() => selectProvider(summary)}
                  className={`p-3 rounded-xl border cursor-pointer transition space-y-2 ${
                    isSelected
                      ? 'bg-indigo-600/15 border-indigo-500/60'
                      : 'echo-surface-elevated hover:border-indigo-500/40'
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="font-medium text-sm truncate">{cfg.name}</div>
                      <div className="text-[11px] echo-text-muted truncate">
                        {t.providers.kinds[cfg.kind]} · {cfg.default_model}
                      </div>
                    </div>
                    <span
                      className={`text-[10px] px-2 py-0.5 rounded-full shrink-0 ${
                        cfg.enabled
                          ? 'bg-emerald-500/15 text-emerald-300 border border-emerald-500/30'
                          : 'bg-slate-500/15 text-slate-300 border border-slate-500/30'
                      }`}
                    >
                      {cfg.enabled ? t.common.enabled : t.common.disabled}
                    </span>
                  </div>

                  <div className="flex items-center justify-between gap-2 text-[11px] echo-text-muted">
                    <span>
                      {summary.has_secret
                        ? summary.secret_masked ?? t.providers.keyConfigured
                        : t.providers.keyMissing}
                    </span>
                    {blocked && (
                      <span className="text-amber-300">{t.models.blockedFreeOnly}</span>
                    )}
                  </div>

                  <div className="flex items-center gap-2 pt-1">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        handleToggleEnabled(summary);
                      }}
                      disabled={busyAction === `toggle-${cfg.id}`}
                      className="text-[11px] px-2 py-1 rounded echo-surface border hover:border-indigo-500/50"
                    >
                      {cfg.enabled
                        ? t.providers.disableProvider
                        : t.providers.enableProvider}
                    </button>
                    {cfg.id !== 'default-gemini' ? (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          handleDelete(cfg.id);
                        }}
                        disabled={busyAction === `delete-${cfg.id}`}
                        className="text-[11px] px-2 py-1 rounded bg-rose-600/15 text-rose-300 border border-rose-500/30 flex items-center gap-1"
                      >
                        <Trash2 className="w-3 h-3" />
                        {t.common.delete}
                      </button>
                    ) : (
                      <span className="text-[10px] echo-text-muted">
                        {t.providers.deleteProtected}
                      </span>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* Add / Edit Form */}
        <form
          onSubmit={handleSave}
          className="lg:col-span-2 echo-surface border rounded-xl p-5 space-y-4"
        >
          <div className="flex items-center justify-between gap-2">
            <h2 className="font-semibold">
              {isCreating ? t.providers.newProvider : t.providers.editProvider}
            </h2>
            {draftHealth && (
              <div
                className={`text-xs px-2.5 py-1 rounded-full border flex items-center gap-1.5 ${
                  draftHealth.status === 'healthy'
                    ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
                    : 'bg-amber-500/15 text-amber-300 border-amber-500/30'
                }`}
              >
                <CheckCircle2 className="w-3.5 h-3.5" />
                {t.providers.healthStatuses[draftHealth.status]}
                {draftHealth.latency_ms !== null ? ` (${draftHealth.latency_ms} ms)` : ''}
              </div>
            )}
          </div>

          {isLocalProviderKind(draft.kind) && (
            <div className="p-3 rounded-lg bg-emerald-500/10 border border-emerald-500/30 text-xs text-emerald-200">
              {t.providers.upcomingLocalInfo}
            </div>
          )}

          {freeOnlyBlocked && (
            <div className="p-3 rounded-lg bg-amber-500/10 border border-amber-500/30 text-xs text-amber-200 flex items-start gap-2">
              <ShieldAlert className="w-4 h-4 text-amber-400 shrink-0 mt-0.5" />
              <span>{t.providers.freeOnlyBlockedWarning}</span>
            </div>
          )}

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <label className="space-y-1">
              <span className="text-xs echo-text-muted">{t.providers.providerName}</span>
              <input
                type="text"
                value={draft.name}
                onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                placeholder="e.g. OpenRouter Free"
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
              />
            </label>

            <label className="space-y-1">
              <span className="text-xs echo-text-muted">{t.providers.providerKind}</span>
              <select
                value={draft.kind}
                disabled={!isCreating && draft.id === 'default-gemini'}
                onChange={(e) => handleKindChange(e.target.value as ProviderKind)}
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm disabled:opacity-60"
              >
                {PROVIDER_KINDS.map((k) => (
                  <option key={k} value={k}>
                    {t.providers.kinds[k]}
                  </option>
                ))}
              </select>
            </label>

            {(draft.kind === 'open_ai_compatible' || isLocalProviderKind(draft.kind)) && (
              <label className="space-y-1 md:col-span-2">
                <span className="text-xs echo-text-muted">{t.providers.baseUrl}</span>
                <input
                  type="url"
                  value={draft.base_url ?? ''}
                  onChange={(e) => {
                    const nextUrl = e.target.value;
                    setDraft((prev) => ({
                      ...prev,
                      base_url: nextUrl,
                      pricing_tier:
                        prev.pricing_tier === 'local_free' &&
                        !canUseLocalFreePricing(prev.kind, nextUrl)
                          ? defaultPricingForKind(prev.kind)
                          : prev.pricing_tier,
                    }));
                  }}
                  placeholder="https://api.example.com/v1"
                  className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
                />
                <span className="block text-[11px] echo-text-muted">
                  {t.providers.baseUrlHint}
                </span>
              </label>
            )}

            <div className="space-y-1 md:col-span-2">
              <span className="text-xs echo-text-muted flex items-center gap-1.5">
                <KeyRound className="w-3.5 h-3.5 text-indigo-400" />
                {t.providers.apiKey}
                {!isCreating && selectedSummary && (
                  <span className="text-[11px] text-indigo-300">
                    (
                    {selectedSummary.has_secret
                      ? `${t.providers.keyConfigured}: ${selectedSummary.secret_masked}`
                      : t.providers.keyMissing}
                    )
                  </span>
                )}
              </span>
              <input
                type="password"
                value={apiKeyInput}
                onChange={(e) => setApiKeyInput(e.target.value)}
                placeholder={t.providers.apiKeyPlaceholder}
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
              />
              <span className="block text-[11px] echo-text-muted">
                {t.providers.keyringNote}
              </span>
            </div>

            <label className="space-y-1">
              <span className="text-xs echo-text-muted">{t.providers.defaultModel}</span>
              <input
                type="text"
                value={draft.default_model}
                onChange={(e) => setDraft({ ...draft, default_model: e.target.value })}
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
              />
            </label>

            <label className="space-y-1">
              <span className="text-xs echo-text-muted">{t.providers.pricingTier}</span>
              <select
                value={draft.pricing_tier}
                onChange={(e) =>
                  setDraft({ ...draft, pricing_tier: e.target.value as PricingTier })
                }
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
              >
                {PRICING_TIERS.map((tier) => (
                  <option
                    key={tier}
                    value={tier}
                    disabled={
                      tier === 'local_free' &&
                      !canUseLocalFreePricing(draft.kind, draft.base_url)
                    }
                  >
                    {t.providers.pricingTiers[tier]}
                  </option>
                ))}
              </select>
            </label>

            {draft.kind === 'gemini' && (
              <label className="space-y-1">
                <span className="text-xs echo-text-muted">{t.providers.liveModel}</span>
                <input
                  type="text"
                  value={draft.live_model ?? ''}
                  onChange={(e) =>
                    setDraft({ ...draft, live_model: e.target.value || null })
                  }
                  className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
                />
              </label>
            )}

            <label className="space-y-1">
              <span className="text-xs echo-text-muted">{t.providers.timeoutSecs}</span>
              <input
                type="number"
                min={5}
                max={300}
                value={draft.timeout_secs}
                onChange={(e) =>
                  setDraft({ ...draft, timeout_secs: Number(e.target.value) || 30 })
                }
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
              />
            </label>

            <label className="space-y-1">
              <span className="text-xs echo-text-muted">{t.providers.temperature}</span>
              <input
                type="number"
                min={0}
                max={2}
                step={0.1}
                value={draft.temperature ?? 0.4}
                onChange={(e) =>
                  setDraft({ ...draft, temperature: Number(e.target.value) })
                }
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
              />
            </label>

            <label className="space-y-1">
              <span className="text-xs echo-text-muted">{t.providers.maxOutputTokens}</span>
              <input
                type="number"
                min={64}
                max={65536}
                value={draft.max_output_tokens ?? 2048}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    max_output_tokens: Number(e.target.value) || null,
                  })
                }
                className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
              />
            </label>
          </div>

          {isPaidPricingTier(draft.pricing_tier) && (
            <label className="flex items-center gap-2 text-xs p-3 rounded-lg echo-surface-elevated border">
              <input
                type="checkbox"
                checked={draft.paid_consent_acknowledged}
                onChange={(e) =>
                  setDraft({ ...draft, paid_consent_acknowledged: e.target.checked })
                }
                className="accent-indigo-500"
              />
              <span>{t.providers.paidConsentLabel}</span>
            </label>
          )}

          <div className="space-y-1.5">
            <div className="text-xs echo-text-muted">{t.providers.capabilitiesTitle}</div>
            <CapabilityBadges capabilities={draftCapabilities} t={t} />
          </div>

          {draftHealth && (
            <div className="text-xs echo-text-muted">{draftHealth.message}</div>
          )}

          {draftDiscovered.length > 0 && (
            <div className="space-y-1.5">
              <div className="text-xs echo-text-muted">{t.providers.refreshModels}</div>
              <div className="flex flex-wrap gap-1.5 max-h-28 overflow-y-auto">
                {draftDiscovered.map((m) => (
                  <button
                    key={m.id}
                    type="button"
                    onClick={() => setDraft({ ...draft, default_model: m.id })}
                    className={`text-xs px-2.5 py-1 rounded-lg border transition ${
                      draft.default_model === m.id
                        ? 'bg-indigo-600/20 border-indigo-500 text-indigo-300'
                        : 'echo-surface-elevated hover:border-indigo-500/40'
                    }`}
                  >
                    {m.display_name || m.id}
                  </button>
                ))}
              </div>
            </div>
          )}

          <div className="flex flex-wrap items-center gap-2 pt-2 border-t border-[var(--border-subtle)]">
            <button
              type="submit"
              disabled={busyAction === 'save'}
              className="px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-sm font-medium"
            >
              {t.common.save}
            </button>
            <button
              type="button"
              onClick={handleTestConnection}
              disabled={isCreating || busyAction === 'test'}
              className="px-3 py-2 rounded-lg echo-surface-elevated border text-sm flex items-center gap-1.5 disabled:opacity-50"
            >
              <Wifi className="w-4 h-4 text-emerald-400" />
              {t.providers.testConnection}
            </button>
            <button
              type="button"
              onClick={handleDiscoverModels}
              disabled={isCreating || busyAction === 'discover'}
              className="px-3 py-2 rounded-lg echo-surface-elevated border text-sm flex items-center gap-1.5 disabled:opacity-50"
            >
              <RefreshCw className="w-4 h-4 text-indigo-400" />
              {t.providers.refreshModels}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
