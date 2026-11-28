import React, { useEffect, useRef, useState } from 'react';
import { CheckCircle2, KeyRound, ShieldAlert, Sparkles, Volume2, X } from 'lucide-react';
import type { TranslationDict } from '../i18n';
import { echoApi } from '../lib/tauri';
import type {
  AppSettings,
  AudioDeviceInfo,
  BillingTier,
  ModelInfo,
} from '../types/echo';
import { AudioMeter, type AudioMeterLevel } from './AudioMeter';

interface OnboardingWizardProps {
  settings: AppSettings;
  models: ModelInfo[];
  t: TranslationDict;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onComplete: () => Promise<void>;
  onClose?: () => void;
}

const TOTAL_STEPS = 10;

export const OnboardingWizard: React.FC<OnboardingWizardProps> = ({
  settings,
  models,
  t,
  onUpdateSettings,
  onComplete,
  onClose,
}) => {
  const [step, setStep] = useState(1);
  const [localSettings, setLocalSettings] = useState<AppSettings>(settings);
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [keyStatus, setKeyStatus] = useState<{ configured: boolean; masked: string | null }>({
    configured: false,
    masked: null,
  });
  const [verifyMsg, setVerifyMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [verifying, setVerifying] = useState(false);
  const [devices, setDevices] = useState<AudioDeviceInfo[]>([]);
  const [testingAudio, setTestingAudio] = useState(false);
  const meterRef = useRef<AudioMeterLevel>({ rms: 0, peak: 0, active: false });

  useEffect(() => {
    echoApi.getApiKeyStatus().then(setKeyStatus).catch(() => undefined);
    echoApi.listAudioDevices().then(setDevices).catch(() => undefined);
    return () => {
      echoApi.stopAudioTest().catch(() => undefined);
    };
  }, []);

  const compatibleModels = models.filter((m) =>
    localSettings.billing_tier === 'free_only' ? m.free_tier_available && !m.deprecated : true
  );
  const liveModels = compatibleModels.filter((m) => m.supports_live_api);
  const textModels = compatibleModels.filter((m) => m.supports_text_endpoint);

  const canProceed = () => {
    if (step === 2) return localSettings.privacy.acknowledged_cloud_processing;
    if (step === 4) return keyStatus.configured || apiKeyInput.trim().length >= 8;
    return true;
  };

  const handleSaveKey = async () => {
    if (!apiKeyInput.trim()) return;
    const status = await echoApi.saveApiKey(apiKeyInput.trim());
    setKeyStatus(status);
    setApiKeyInput('');
    setVerifyMsg(null);
  };

  const handleVerifyKey = async () => {
    setVerifying(true);
    try {
      const res = await echoApi.verifyApiKey(apiKeyInput.trim() || undefined);
      setVerifyMsg({ ok: res.valid, text: res.message });
    } catch (err) {
      setVerifyMsg({ ok: false, text: err instanceof Error ? err.message : String(err) });
    } finally {
      setVerifying(false);
    }
  };

  const toggleAudioTest = async () => {
    if (testingAudio) {
      await echoApi.stopAudioTest();
      meterRef.current = { rms: 0, peak: 0, active: false };
      setTestingAudio(false);
    } else {
      await echoApi.startAudioTest((ev) => {
        if (ev.type === 'audio_level') {
          meterRef.current = { rms: ev.rms, peak: ev.peak, active: ev.active };
        }
      });
      setTestingAudio(true);
    }
  };

  const handleNext = async () => {
    if (step === 4 && apiKeyInput.trim() && !keyStatus.configured) {
      await handleSaveKey();
    }
    if (step < TOTAL_STEPS) {
      setStep(step + 1);
    } else {
      await echoApi.stopAudioTest().catch(() => undefined);
      await onUpdateSettings({ ...localSettings, onboarding_completed: true });
      await onComplete();
    }
  };

  const stepLabel = t.onboarding.stepOf
    .replace('{step}', String(step))
    .replace('{total}', String(TOTAL_STEPS));

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4">
      <div className="echo-surface border rounded-2xl w-full max-w-2xl shadow-2xl overflow-hidden flex flex-col">
        <div className="flex items-center justify-between px-6 py-4 border-b border-[var(--border-subtle)]">
          <div className="flex items-center gap-2.5">
            <Sparkles className="w-5 h-5 text-indigo-400" />
            <span className="font-semibold text-sm">{t.app.onboarding}</span>
            <span className="text-xs echo-text-muted px-2 py-0.5 rounded-full echo-surface-elevated border">
              {stepLabel}
            </span>
          </div>
          {onClose && (
            <button
              onClick={onClose}
              className="p-1.5 rounded-lg hover:bg-white/10 echo-text-muted"
              aria-label={t.common.close}
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>

        <div className="w-full h-1 bg-[var(--bg-tertiary)]">
          <div
            className="h-full bg-gradient-to-r from-indigo-500 to-violet-500 transition-all duration-200"
            style={{ width: `${(step / TOTAL_STEPS) * 100}%` }}
          />
        </div>

        <div className="p-6 min-h-[300px] flex flex-col justify-between gap-4">
          {step === 1 && (
            <div className="space-y-3">
              <h2 className="text-xl font-semibold">{t.onboarding.welcomeTitle}</h2>
              <p className="text-sm echo-text-muted leading-relaxed">{t.onboarding.welcomeBody}</p>
              <div className="grid grid-cols-3 gap-3 pt-2">
                {(['en', 'uk', 'ru'] as const).map((lang) => (
                  <button
                    key={lang}
                    onClick={() => setLocalSettings({ ...localSettings, ui_language: lang })}
                    className={`px-3 py-2 rounded-lg border text-sm font-medium transition ${
                      localSettings.ui_language === lang
                        ? 'border-indigo-500 bg-indigo-500/15 text-indigo-300'
                        : 'echo-surface-elevated'
                    }`}
                  >
                    {lang === 'en' ? 'English' : lang === 'uk' ? 'Українська' : 'Русский'}
                  </button>
                ))}
              </div>
            </div>
          )}

          {step === 2 && (
            <div className="space-y-4">
              <div className="flex items-center gap-2 text-amber-400">
                <ShieldAlert className="w-5 h-5" />
                <h2 className="text-xl font-semibold text-[var(--text-primary)]">{t.onboarding.privacyTitle}</h2>
              </div>
              <p className="text-sm echo-text-muted leading-relaxed">{t.onboarding.privacyBody}</p>
              <label className="flex items-start gap-3 p-3.5 rounded-xl echo-surface-elevated border cursor-pointer">
                <input
                  type="checkbox"
                  checked={localSettings.privacy.acknowledged_cloud_processing}
                  onChange={(e) =>
                    setLocalSettings({
                      ...localSettings,
                      privacy: {
                        ...localSettings.privacy,
                        acknowledged_cloud_processing: e.target.checked,
                      },
                    })
                  }
                  className="mt-1 accent-indigo-500"
                />
                <span className="text-sm">{t.onboarding.privacyAck}</span>
              </label>
            </div>
          )}

          {step === 3 && (
            <div className="space-y-4">
              <h2 className="text-xl font-semibold">{t.onboarding.billingTitle}</h2>
              <p className="text-sm echo-text-muted">{t.onboarding.billingBody}</p>
              <div className="grid grid-cols-2 gap-3">
                {(['free_only', 'credits_paid'] as BillingTier[]).map((tier) => (
                  <button
                    key={tier}
                    onClick={() => setLocalSettings({ ...localSettings, billing_tier: tier })}
                    className={`p-4 rounded-xl border text-left transition ${
                      localSettings.billing_tier === tier
                        ? 'border-indigo-500 bg-indigo-500/15'
                        : 'echo-surface-elevated'
                    }`}
                  >
                    <div className="font-semibold text-sm">
                      {tier === 'free_only' ? t.common.freeOnly : t.common.creditsPaid}
                    </div>
                    <div className="text-xs echo-text-muted mt-1">
                      {tier === 'free_only' ? t.onboarding.freeOnlyDesc : t.onboarding.creditsPaidDesc}
                    </div>
                  </button>
                ))}
              </div>
              <div className="p-3 rounded-lg bg-amber-500/10 border border-amber-500/30 text-xs text-amber-200 leading-relaxed">
                {t.onboarding.billingDisclosure}
              </div>
            </div>
          )}

          {step === 4 && (
            <div className="space-y-4">
              <div className="flex items-center gap-2">
                <KeyRound className="w-5 h-5 text-indigo-400" />
                <h2 className="text-xl font-semibold">{t.onboarding.apiKeyTitle}</h2>
              </div>
              <p className="text-sm echo-text-muted">{t.onboarding.apiKeyBody}</p>
              {keyStatus.configured && (
                <div className="text-xs px-3 py-2 rounded-lg bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                  {t.dashboard.keyConfigured}: {keyStatus.masked}
                </div>
              )}
              <div className="flex gap-2">
                <input
                  type="password"
                  value={apiKeyInput}
                  onChange={(e) => setApiKeyInput(e.target.value)}
                  placeholder={t.settings.apiKeyPlaceholder}
                  className="flex-1 px-3 py-2 rounded-lg echo-surface-elevated border text-sm focus:outline-none focus:border-indigo-500"
                />
                <button
                  onClick={handleSaveKey}
                  disabled={!apiKeyInput.trim()}
                  className="px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white text-sm font-medium"
                >
                  {t.settings.saveKey}
                </button>
              </div>
            </div>
          )}

          {step === 5 && (
            <div className="space-y-4">
              <h2 className="text-xl font-semibold">{t.onboarding.verifyTitle}</h2>
              <p className="text-sm echo-text-muted">{t.onboarding.verifyBody}</p>
              <div className="flex items-center gap-3">
                <button
                  onClick={handleVerifyKey}
                  disabled={verifying}
                  className="px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-sm font-medium"
                >
                  {verifying ? t.common.loading : t.settings.verifyKey}
                </button>
                {verifyMsg && (
                  <span className={`text-sm ${verifyMsg.ok ? 'text-emerald-400' : 'text-rose-400'}`}>
                    {verifyMsg.text}
                  </span>
                )}
              </div>
            </div>
          )}

          {step === 6 && (
            <div className="space-y-3">
              <h2 className="text-xl font-semibold">{t.onboarding.compatTitle}</h2>
              <p className="text-sm echo-text-muted">{t.onboarding.compatBody}</p>
              <div className="max-h-52 overflow-y-auto space-y-2 pr-1">
                {compatibleModels.map((m) => (
                  <div key={m.id} className="p-3 rounded-lg echo-surface-elevated border flex items-center justify-between">
                    <div>
                      <div className="text-sm font-medium">{m.display_name}</div>
                      <div className="text-xs echo-text-muted">{m.notes}</div>
                    </div>
                    <span className="text-xs px-2 py-0.5 rounded bg-indigo-500/20 text-indigo-300">
                      {m.supports_live_api ? t.models.liveApi : t.models.textRest}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}

          {step === 7 && (
            <div className="space-y-4">
              <h2 className="text-xl font-semibold">{t.onboarding.modelChoiceTitle}</h2>
              <p className="text-sm echo-text-muted">{t.onboarding.modelChoiceBody}</p>
              <div className="space-y-3">
                <label className="block space-y-1">
                  <span className="text-xs font-medium echo-text-muted">{t.models.activeLive}</span>
                  <select
                    value={localSettings.live_model}
                    onChange={(e) => setLocalSettings({ ...localSettings, live_model: e.target.value })}
                    className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
                  >
                    {liveModels.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.display_name}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="block space-y-1">
                  <span className="text-xs font-medium echo-text-muted">{t.models.activeText}</span>
                  <select
                    value={localSettings.text_model}
                    onChange={(e) => setLocalSettings({ ...localSettings, text_model: e.target.value })}
                    className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
                  >
                    {textModels.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.display_name}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
            </div>
          )}

          {step === 8 && (
            <div className="space-y-4">
              <h2 className="text-xl font-semibold">{t.onboarding.audioSelectTitle}</h2>
              <p className="text-sm echo-text-muted">{t.onboarding.audioSelectBody}</p>
              <div className="grid grid-cols-3 gap-2.5">
                {(['system_audio', 'microphone', 'combined'] as const).map((kind) => (
                  <button
                    key={kind}
                    onClick={() => setLocalSettings({ ...localSettings, audio_mode: { kind } })}
                    className={`p-3 rounded-xl border text-xs font-medium transition ${
                      localSettings.audio_mode.kind === kind
                        ? 'border-indigo-500 bg-indigo-500/15 text-indigo-300'
                        : 'echo-surface-elevated'
                    }`}
                  >
                    {kind === 'system_audio'
                      ? t.settings.systemAudio
                      : kind === 'microphone'
                        ? t.settings.microphone
                        : t.settings.combined}
                  </button>
                ))}
              </div>
              {devices.length > 0 && (
                <div className="text-xs echo-text-muted">
                  {devices.length} audio endpoint(s) detected.
                </div>
              )}
            </div>
          )}

          {step === 9 && (
            <div className="space-y-4">
              <div className="flex items-center gap-2">
                <Volume2 className="w-5 h-5 text-indigo-400" />
                <h2 className="text-xl font-semibold">{t.onboarding.audioTestTitle}</h2>
              </div>
              <p className="text-sm echo-text-muted">{t.onboarding.audioTestBody}</p>
              <div className="p-4 rounded-xl echo-surface-elevated border space-y-3">
                <AudioMeter levelRef={meterRef} reducedPowerMode={localSettings.reduced_power_mode} height={48} />
                <button
                  onClick={toggleAudioTest}
                  className={`px-4 py-2 rounded-lg text-sm font-medium text-white ${
                    testingAudio ? 'bg-rose-600 hover:bg-rose-500' : 'bg-indigo-600 hover:bg-indigo-500'
                  }`}
                >
                  {testingAudio ? t.onboarding.stopTest : t.onboarding.startTest}
                </button>
              </div>
            </div>
          )}

          {step === 10 && (
            <div className="space-y-3">
              <div className="flex items-center gap-2 text-emerald-400">
                <CheckCircle2 className="w-6 h-6" />
                <h2 className="text-xl font-semibold text-[var(--text-primary)]">{t.onboarding.readyTitle}</h2>
              </div>
              <p className="text-sm echo-text-muted">{t.onboarding.readyBody}</p>
            </div>
          )}

          <div className="flex items-center justify-between pt-4 border-t border-[var(--border-subtle)]">
            <button
              onClick={() => setStep(Math.max(1, step - 1))}
              disabled={step === 1}
              className="px-4 py-2 rounded-lg echo-surface-elevated border text-sm disabled:opacity-40"
            >
              {t.common.back}
            </button>
            <button
              onClick={handleNext}
              disabled={!canProceed()}
              className="px-5 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white text-sm font-medium"
            >
              {step === TOTAL_STEPS ? t.common.finish : t.common.next}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
