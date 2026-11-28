import React, { useState } from 'react';
import { AlertTriangle, RotateCcw, ShieldCheck } from 'lucide-react';
import type { TranslationDict } from '../i18n';
import type { AppSettings, UsageLimits, UsageSnapshot } from '../types/echo';

interface UsageViewProps {
  settings: AppSettings;
  usage: UsageSnapshot;
  t: TranslationDict;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
  onResetUsage: () => Promise<void>;
}

export const UsageView: React.FC<UsageViewProps> = ({
  settings,
  usage,
  t,
  onUpdateSettings,
  onResetUsage,
}) => {
  const [limits, setLimits] = useState<UsageLimits>(settings.usage_limits);
  const [saved, setSaved] = useState(false);

  const handleSaveLimits = async (e: React.FormEvent) => {
    e.preventDefault();
    await onUpdateSettings({ ...settings, usage_limits: limits });
    setSaved(true);
    setTimeout(() => setSaved(false), 1500);
  };

  const metrics = [
    { label: t.usage.sessions, value: usage.sessions_count },
    { label: t.usage.audioSeconds, value: usage.audio_seconds_sent },
    { label: t.usage.imageFrames, value: usage.image_frames_sent },
    { label: t.usage.requests, value: usage.requests_count },
    { label: t.usage.promptTokens, value: usage.prompt_tokens },
    { label: t.usage.responseTokens, value: usage.response_tokens },
    { label: t.usage.totalTokens, value: usage.total_tokens },
    { label: t.usage.estimatedCost, value: `$${usage.estimated_cost_usd.toFixed(4)}` },
  ];

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between gap-4">
        <h1 className="text-2xl font-bold">{t.usage.title}</h1>
        <button
          onClick={onResetUsage}
          className="px-3 py-2 rounded-lg echo-surface-elevated border text-xs font-medium flex items-center gap-1.5 hover:border-indigo-500/50"
        >
          <RotateCcw className="w-3.5 h-3.5" />
          {t.usage.resetDaily}
        </button>
      </div>

      <div className="p-4 rounded-xl bg-amber-500/10 border border-amber-500/30 flex items-start gap-3 text-xs text-amber-200">
        <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0 mt-0.5" />
        <div className="space-y-1">
          <div>{t.usage.localEstimateBanner}</div>
          <div className="opacity-85">{t.usage.privacyBanner}</div>
          <div className="opacity-90">{t.onboarding.billingDisclosure}</div>
        </div>
      </div>

      <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
        {metrics.map((m) => (
          <div key={m.label} className="echo-surface border rounded-xl p-4">
            <div className="text-xs echo-text-muted">{m.label}</div>
            <div className="text-xl font-bold mt-1">{m.value}</div>
          </div>
        ))}
      </div>

      <form onSubmit={handleSaveLimits} className="echo-surface border rounded-xl p-5 space-y-4">
        <div className="flex items-center gap-2">
          <ShieldCheck className="w-4 h-4 text-indigo-400" />
          <h2 className="font-semibold">{t.usage.limitsTitle}</h2>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.usage.maxSessionMin}</span>
            <input
              type="number"
              min={1}
              value={limits.max_session_minutes}
              onChange={(e) => setLimits({ ...limits, max_session_minutes: Number(e.target.value) })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            />
          </label>
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.usage.maxDailyReq}</span>
            <input
              type="number"
              min={1}
              value={limits.max_daily_requests}
              onChange={(e) => setLimits({ ...limits, max_daily_requests: Number(e.target.value) })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            />
          </label>
          <label className="space-y-1">
            <span className="text-xs echo-text-muted">{t.usage.maxEstUsd}</span>
            <input
              type="number"
              min={0}
              step={0.1}
              value={limits.max_estimated_usd}
              onChange={(e) => setLimits({ ...limits, max_estimated_usd: Number(e.target.value) })}
              className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
            />
          </label>
        </div>

        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={limits.stop_on_limit}
            onChange={(e) => setLimits({ ...limits, stop_on_limit: e.target.checked })}
            className="accent-indigo-500"
          />
          {t.usage.stopOnLimit}
        </label>

        <button
          type="submit"
          className="px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-sm font-medium"
        >
          {saved ? t.common.copied : t.common.save}
        </button>
      </form>
    </div>
  );
};
