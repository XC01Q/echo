import React, { useEffect, useState } from 'react';
import { KeyRound, Shield, Trash2 } from 'lucide-react';
import type { TranslationDict } from '../i18n';
import { canProviderUseVision, echoApi } from '../lib/tauri';
import type {
  AnswerProfile,
  ApiKeyStatus,
  AppMode,
  AppSettings,
  AudioDeviceInfo,
  AudioProcessInfo,
  BillingTier,
  LanguagePreference,
  ProviderSummary,
  ThemeMode,
  UiLanguage,
} from '../types/echo';
import { CapabilityBadges } from './ProvidersView';

interface SettingsViewProps {
  settings: AppSettings;
  keyStatus: ApiKeyStatus;
  providers: ProviderSummary[];
  t: TranslationDict;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onKeyStatusChange: (status: ApiKeyStatus) => void;
}

export const SettingsView: React.FC<SettingsViewProps> = ({
  settings,
  keyStatus,
  providers,
  t,
  onUpdateSettings,
  onKeyStatusChange,
}) => {
  const activeLlmProvider =
    providers.find((p) => p.config.id === settings.active_llm_provider_id) ??
    providers.find((p) => p.config.id === 'default-gemini') ??
    null;
  const activeVisionProvider =
    providers.find((p) => p.config.id === settings.active_vision_provider_id) ??
    activeLlmProvider;
  const visionSupported = canProviderUseVision(activeVisionProvider);
  const privacyBadge =
    settings.processing_mode === 'offline'
      ? t.providers.privacyOfflineBadge
      : settings.processing_mode === 'hybrid'
        ? t.providers.privacyHybridBadge
        : t.providers.privacyCloudBadge;
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [verifyMsg, setVerifyMsg] = useState<string | null>(null);
  const [devices, setDevices] = useState<AudioDeviceInfo[]>([]);
  const [processes, setProcesses] = useState<AudioProcessInfo[]>([]);

  useEffect(() => {
    echoApi.listAudioDevices().then(setDevices).catch(() => undefined);
    echoApi.listAudioProcesses().then(setProcesses).catch(() => undefined);
  }, []);

  const update = (patch: Partial<AppSettings>) => onUpdateSettings({ ...settings, ...patch });

  const handleSaveKey = async () => {
    if (!apiKeyInput.trim()) return;
    const status = await echoApi.saveApiKey(apiKeyInput.trim());
    onKeyStatusChange(status);
    setApiKeyInput('');
    setVerifyMsg(null);
  };

  const handleVerifyKey = async () => {
    const res = await echoApi.verifyApiKey(apiKeyInput.trim() || undefined);
    setVerifyMsg(res.message);
  };

  const handleDeleteKey = async () => {
    const status = await echoApi.deleteApiKey();
    onKeyStatusChange(status);
    setVerifyMsg(null);
  };

  return (
    <div className="space-y-6 max-w-4xl">
      <h1 className="text-2xl font-bold">{t.settings.title}</h1>

      <section className="echo-surface border rounded-xl p-5 space-y-3">
        <div className="flex items-center gap-2">
          <KeyRound className="w-4 h-4 text-indigo-400" />
          <h2 className="font-semibold">{t.settings.apiKeySection}</h2>
        </div>
        <div className="text-xs echo-text-muted">
          {keyStatus.configured ? `${t.dashboard.keyConfigured}: ${keyStatus.masked}` : t.dashboard.keyMissing}
        </div>
        <div className="flex flex-wrap gap-2">
          <input
            type="password"
            value={apiKeyInput}
            onChange={(e) => setApiKeyInput(e.target.value)}
            placeholder={t.settings.apiKeyPlaceholder}
            className="flex-1 min-w-[220px] px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
          />
          <button
            onClick={handleSaveKey}
            disabled={!apiKeyInput.trim()}
            className="px-3 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white text-sm"
          >
            {t.settings.saveKey}
          </button>
          <button
            onClick={handleVerifyKey}
            className="px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
          >
            {t.settings.verifyKey}
          </button>
          {keyStatus.configured && (
            <button
              onClick={handleDeleteKey}
              className="px-3 py-2 rounded-lg bg-rose-600/20 text-rose-300 border border-rose-500/30 text-sm flex items-center gap-1"
            >
              <Trash2 className="w-3.5 h-3.5" />
              {t.settings.deleteKey}
            </button>
          )}
        </div>
        {verifyMsg && <div className="text-xs text-indigo-300">{verifyMsg}</div>}
      </section>

      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <h2 className="font-semibold">{t.settings.assistantSection}</h2>
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.appMode}</span>
            <select
              value={settings.app_mode}
              onChange={(e) => update({ app_mode: e.target.value as AppMode })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              {(Object.keys(t.modes) as AppMode[]).map((m) => (
                <option key={m} value={m}>
                  {t.modes[m]}
                </option>
              ))}
            </select>
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.answerProfile}</span>
            <select
              value={settings.answer_profile}
              onChange={(e) => update({ answer_profile: e.target.value as AnswerProfile })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              {(Object.keys(t.profiles) as AnswerProfile[]).map((p) => (
                <option key={p} value={p}>
                  {t.profiles[p]}
                </option>
              ))}
            </select>
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.responseLang}</span>
            <select
              value={settings.response_language.kind}
              onChange={(e) => {
                const kind = e.target.value as LanguagePreference['kind'];
                update({
                  response_language:
                    kind === 'other' ? { kind: 'other', value: 'English' } : { kind },
                });
              }}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="auto">Auto</option>
              <option value="english">English</option>
              <option value="ukrainian">Українська</option>
              <option value="russian">Русский</option>
            </select>
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.uiLang}</span>
            <select
              value={settings.ui_language}
              onChange={(e) => update({ ui_language: e.target.value as UiLanguage })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="en">English</option>
              <option value="uk">Українська</option>
              <option value="ru">Русский</option>
            </select>
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.theme}</span>
            <select
              value={settings.theme}
              onChange={(e) => update({ theme: e.target.value as ThemeMode })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="dark">{t.settings.dark}</option>
              <option value="light">{t.settings.light}</option>
            </select>
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.billingSection}</span>
            <select
              value={settings.billing_tier}
              onChange={(e) => update({ billing_tier: e.target.value as BillingTier })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="free_only">{t.common.freeOnly}</option>
              <option value="credits_paid">{t.common.creditsPaid}</option>
            </select>
          </label>
        </div>

        <div className="p-3 rounded-lg bg-amber-500/10 border border-amber-500/30 text-xs text-amber-200 leading-relaxed">
          {t.onboarding.billingDisclosure}
        </div>

        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={settings.reduced_power_mode}
            onChange={(e) => update({ reduced_power_mode: e.target.checked })}
            className="accent-indigo-500"
          />
          {t.settings.reducedPower}
        </label>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.domainTopic}</span>
            <input
              type="text"
              value={settings.domain_topic ?? ''}
              onChange={(e) => update({ domain_topic: e.target.value || null })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            />
          </label>
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.customInstructions}</span>
            <input
              type="text"
              value={settings.custom_instructions ?? ''}
              onChange={(e) => update({ custom_instructions: e.target.value || null })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            />
          </label>
        </div>
      </section>

      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <h2 className="font-semibold">{t.settings.audioSection}</h2>
        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.audioMode}</span>
            <select
              value={settings.audio_mode.kind}
              onChange={(e) => {
                const kind = e.target.value;
                if (kind === 'application_process' && processes.length > 0) {
                  update({
                    audio_mode: {
                      kind: 'application_process',
                      pid: processes[0].pid,
                      name: processes[0].name,
                    },
                  });
                } else if (kind === 'system_audio' || kind === 'microphone' || kind === 'combined') {
                  update({ audio_mode: { kind } });
                }
              }}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="system_audio">{t.settings.systemAudio}</option>
              <option value="microphone">{t.settings.microphone}</option>
              <option value="combined">{t.settings.combined}</option>
              <option value="application_process">{t.settings.appProcess}</option>
            </select>
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.systemDevice}</span>
            <select
              value={settings.system_device_id ?? ''}
              onChange={(e) => update({ system_device_id: e.target.value || null })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="">Default</option>
              {devices
                .filter((d) => d.kind !== 'microphone')
                .map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name}
                  </option>
                ))}
            </select>
          </label>

          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.micDevice}</span>
            <select
              value={settings.mic_device_id ?? ''}
              onChange={(e) => update({ mic_device_id: e.target.value || null })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            >
              <option value="">Default</option>
              {devices
                .filter((d) => d.kind === 'microphone')
                .map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name}
                  </option>
                ))}
            </select>
          </label>
        </div>
      </section>

      <section className="echo-surface border rounded-xl p-5 space-y-4">
        <h2 className="font-semibold">{t.settings.overlaySection}</h2>
        <div className="grid grid-cols-1 md:grid-cols-3 gap-4 items-center">
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={settings.overlay.always_on_top}
              onChange={(e) =>
                update({ overlay: { ...settings.overlay, always_on_top: e.target.checked } })
              }
              className="accent-indigo-500"
            />
            {t.settings.alwaysOnTop}
          </label>
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">
              {t.settings.opacity}: {Math.round(settings.overlay.opacity * 100)}%
            </span>
            <input
              type="range"
              min={0.5}
              max={1}
              step={0.05}
              value={settings.overlay.opacity}
              onChange={(e) =>
                update({ overlay: { ...settings.overlay, opacity: Number(e.target.value) } })
              }
              className="w-full accent-indigo-500"
            />
          </label>
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.settings.fontSize}</span>
            <input
              type="number"
              min={11}
              max={24}
              value={settings.overlay.font_size_px}
              onChange={(e) =>
                update({ overlay: { ...settings.overlay, font_size_px: Number(e.target.value) } })
              }
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            />
          </label>
        </div>
      </section>

      <section className="echo-surface border rounded-xl p-5 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="font-semibold">{t.settings.screenSection} & {t.settings.privacySection}</h2>
          <span className="text-xs px-2.5 py-1 rounded-full echo-surface-elevated border flex items-center gap-1.5">
            <Shield className="w-3.5 h-3.5 text-emerald-400" />
            {privacyBadge}
          </span>
        </div>
        {activeLlmProvider && (
          <div className="space-y-1.5">
            <div className="text-xs echo-text-muted">
              {t.providers.llmProvider}: {activeLlmProvider.config.name} ({activeLlmProvider.config.default_model})
            </div>
            <CapabilityBadges capabilities={activeLlmProvider.capabilities} t={t} />
          </div>
        )}
        <label className={`flex items-center gap-2 text-sm ${!visionSupported ? 'opacity-50' : ''}`}>
          <input
            type="checkbox"
            disabled={!visionSupported}
            checked={visionSupported && settings.screen_capture.enabled}
            onChange={(e) =>
              update({ screen_capture: { ...settings.screen_capture, enabled: e.target.checked } })
            }
            className="accent-indigo-500"
          />
          {t.settings.screenEnabled}
        </label>
        {!visionSupported && (
          <div className="text-xs text-amber-300">{t.providers.visionDisabledHint}</div>
        )}
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={settings.privacy.save_transcripts}
            onChange={(e) =>
              update({ privacy: { ...settings.privacy, save_transcripts: e.target.checked } })
            }
            className="accent-indigo-500"
          />
          {t.settings.saveTranscripts}
        </label>
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={settings.privacy.save_raw_audio}
            onChange={(e) =>
              update({ privacy: { ...settings.privacy, save_raw_audio: e.target.checked } })
            }
            className="accent-indigo-500"
          />
          {t.settings.saveRawAudio}
        </label>
      </section>

      <section className="echo-surface border rounded-xl p-5 space-y-3">
        <h2 className="font-semibold">{t.settings.shortcutsSection}</h2>
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {(Object.entries(settings.shortcuts) as [keyof AppSettings['shortcuts'], string][]).map(
            ([key, val]) => (
              <label key={key} className="space-y-1">
                <span className="text-xs echo-text-muted">{key}</span>
                <input
                  type="text"
                  value={val}
                  onChange={(e) =>
                    update({ shortcuts: { ...settings.shortcuts, [key]: e.target.value } })
                  }
                  className="w-full px-3 py-1.5 rounded-lg echo-surface-elevated border text-xs font-mono"
                />
              </label>
            )
          )}
        </div>
      </section>
    </div>
  );
};
