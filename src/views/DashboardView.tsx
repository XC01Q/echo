import React from 'react';
import { Activity, Cpu, Headphones, KeyRound, Play, Shield, Sparkles } from 'lucide-react';
import type { TranslationDict } from '../i18n';
import type {
  ApiKeyStatus,
  AppSettings,
  ProviderSummary,
  SessionRecord,
  UsageSnapshot,
} from '../types/echo';
import { CapabilityBadges } from './ProvidersView';

interface DashboardViewProps {
  settings: AppSettings;
  keyStatus: ApiKeyStatus;
  usage: UsageSnapshot;
  sessions: SessionRecord[];
  providers: ProviderSummary[];
  t: TranslationDict;
  onStartListening: () => void;
  onNavigate: (
    tab: 'live' | 'settings' | 'history' | 'usage' | 'models' | 'local_models' | 'providers'
  ) => void;
}

export const DashboardView: React.FC<DashboardViewProps> = ({
  settings,
  keyStatus,
  usage,
  sessions,
  providers,
  t,
  onStartListening,
  onNavigate,
}) => {
  const activeProvider =
    providers.find((p) => p.config.id === settings.active_llm_provider_id) ??
    providers.find((p) => p.config.id === 'default-gemini') ??
    null;

  const sttLabel =
    settings.active_stt_engine === 'whisper_server'
      ? t.providers.sttWhisperServer
      : settings.active_stt_engine === 'whisper_cli'
        ? t.providers.sttWhisperCli
        : t.providers.sttGeminiLive;

  const privacyBadge =
    settings.processing_mode === 'offline'
      ? settings.offline_settings.strict_offline
        ? t.providers.privacyOfflineBadge
        : t.providers.offlineLocalBadge
      : settings.processing_mode === 'hybrid'
        ? t.providers.privacyHybridBadge
        : t.providers.privacyCloudBadge;

  const isOffline = settings.processing_mode === 'offline';

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="space-y-1">
          <div className="flex flex-wrap items-center gap-2.5">
            <h1 className="text-2xl font-bold">{t.dashboard.title}</h1>
            <span
              className={`text-xs px-2.5 py-0.5 rounded-full border flex items-center gap-1.5 ${
                isOffline
                  ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
                  : settings.processing_mode === 'hybrid'
                    ? 'bg-indigo-500/15 text-indigo-300 border-indigo-500/30'
                    : 'echo-surface-elevated echo-text-muted'
              }`}
            >
              <Shield className="w-3 h-3 text-emerald-400" />
              {privacyBadge}
            </span>
          </div>
          <p className="text-sm echo-text-muted">{t.app.subtitle}</p>
        </div>
        <div className="flex items-center gap-2.5">
          <button
            onClick={onStartListening}
            className="px-4 py-2.5 rounded-xl bg-gradient-to-r from-indigo-600 to-violet-600 hover:from-indigo-500 hover:to-violet-500 text-white text-sm font-medium flex items-center gap-2 shadow-lg shadow-indigo-500/20"
          >
            <Play className="w-4 h-4" />
            {t.dashboard.quickStart}
          </button>
          <button
            onClick={() => onNavigate('live')}
            className="px-4 py-2.5 rounded-xl echo-surface-elevated border text-sm font-medium hover:border-indigo-500/50"
          >
            {t.dashboard.openLive}
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-4">
        <button
          onClick={() => onNavigate(isOffline ? 'providers' : 'settings')}
          className="echo-surface border rounded-xl p-4 text-left hover:border-indigo-500/50 transition"
        >
          <div className="flex items-center justify-between mb-2">
            <span className="text-xs echo-text-muted">{t.dashboard.connectionStatus}</span>
            {isOffline ? (
              <Shield className="w-4 h-4 text-emerald-400" />
            ) : (
              <KeyRound className={`w-4 h-4 ${keyStatus.configured ? 'text-emerald-400' : 'text-amber-400'}`} />
            )}
          </div>
          <div className="font-semibold text-sm">
            {isOffline
              ? privacyBadge
              : keyStatus.configured
                ? t.dashboard.keyConfigured
                : t.dashboard.keyMissing}
          </div>
          <div className="text-xs echo-text-muted mt-1">
            {isOffline ? t.dashboard.offlineNoKeyNeeded : keyStatus.masked ?? '—'}
          </div>
        </button>

        <button
          onClick={() => onNavigate('providers')}
          className="echo-surface border rounded-xl p-4 text-left hover:border-indigo-500/50 transition"
        >
          <div className="flex items-center justify-between mb-2">
            <span className="text-xs echo-text-muted">{t.dashboard.selectedModels}</span>
            <Cpu className="w-4 h-4 text-indigo-400" />
          </div>
          <div className="font-semibold text-sm truncate">
            {activeProvider ? activeProvider.config.name : settings.live_model}
          </div>
          <div className="text-xs echo-text-muted mt-1 truncate">
            {settings.processing_mode === 'hybrid' || isOffline
              ? `${sttLabel} (${settings.local_stt.model_id}) → ${activeProvider ? activeProvider.config.default_model : settings.offline_settings.active_llm_model_id ?? settings.text_model}`
              : activeProvider
                ? activeProvider.config.default_model
                : settings.text_model}
          </div>
        </button>

        <button
          onClick={() => onNavigate('settings')}
          className="echo-surface border rounded-xl p-4 text-left hover:border-indigo-500/50 transition"
        >
          <div className="flex items-center justify-between mb-2">
            <span className="text-xs echo-text-muted">{t.dashboard.audioSource}</span>
            <Headphones className="w-4 h-4 text-violet-400" />
          </div>
          <div className="font-semibold text-sm">
            {settings.audio_mode.kind === 'system_audio'
              ? t.settings.systemAudio
              : settings.audio_mode.kind === 'microphone'
                ? t.settings.microphone
                : settings.audio_mode.kind === 'combined'
                  ? t.settings.combined
                  : settings.audio_mode.name}
          </div>
          <div className="text-xs echo-text-muted mt-1">{t.modes[settings.app_mode]}</div>
        </button>

        <button
          onClick={() => onNavigate('usage')}
          className="echo-surface border rounded-xl p-4 text-left hover:border-indigo-500/50 transition"
        >
          <div className="flex items-center justify-between mb-2">
            <span className="text-xs echo-text-muted">{t.dashboard.usageCard}</span>
            <Activity className="w-4 h-4 text-emerald-400" />
          </div>
          <div className="font-semibold text-sm">
            {usage.requests_count} {t.dashboard.requests} · {usage.total_tokens} {t.dashboard.tokens}
          </div>
          <div className="text-xs echo-text-muted mt-1">
            {t.dashboard.estCost}: ${usage.estimated_cost_usd.toFixed(4)}
          </div>
        </button>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        <div className="lg:col-span-2 echo-surface border rounded-xl p-5 space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="font-semibold">{t.dashboard.recentSessions}</h2>
            <button onClick={() => onNavigate('history')} className="text-xs text-indigo-400 hover:underline">
              {t.nav.history}
            </button>
          </div>
          {sessions.length === 0 ? (
            <div className="text-sm echo-text-muted py-6 text-center">{t.common.noData}</div>
          ) : (
            <div className="space-y-2">
              {sessions.slice(0, 5).map((s) => (
                <div
                  key={s.id}
                  className="p-3 rounded-lg echo-surface-elevated border flex items-center justify-between"
                >
                  <div>
                    <div className="text-sm font-medium">{s.title}</div>
                    <div className="text-xs echo-text-muted">
                      {t.modes[s.mode]} · {s.model_id}
                    </div>
                  </div>
                  <div className="text-xs echo-text-muted">{s.total_tokens} tok</div>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="echo-surface border rounded-xl p-5 space-y-3">
          <div className="flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-indigo-400" />
            <h2 className="font-semibold">{t.dashboard.activeMode}</h2>
          </div>
          <div className="p-3 rounded-lg echo-surface-elevated border space-y-1">
            <div className="text-sm font-medium">{t.modes[settings.app_mode]}</div>
            <div className="text-xs echo-text-muted">
              {t.settings.answerProfile}: {t.profiles[settings.answer_profile]}
            </div>
            <div className="text-xs echo-text-muted">
              {t.settings.billingSection}:{' '}
              {settings.billing_tier === 'free_only' ? t.common.freeOnly : t.common.creditsPaid}
            </div>
            <div className="text-xs echo-text-muted flex items-center gap-1.5 pt-1">
              <Shield className="w-3.5 h-3.5 text-emerald-400" />
              <span>{privacyBadge}</span>
            </div>
          </div>
          {activeProvider && (
            <CapabilityBadges capabilities={activeProvider.capabilities} t={t} />
          )}
          <p className="text-xs echo-text-muted">{t.dashboard.estimateDisclaimer}</p>
        </div>
      </div>
    </div>
  );
};
