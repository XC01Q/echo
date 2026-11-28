import React from 'react';
import { Check, Lock } from 'lucide-react';
import type { TranslationDict } from '../i18n';
import type { AppSettings, ModelInfo } from '../types/echo';

interface ModelsViewProps {
  settings: AppSettings;
  models: ModelInfo[];
  t: TranslationDict;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
}

export const ModelsView: React.FC<ModelsViewProps> = ({
  settings,
  models,
  t,
  onUpdateSettings,
}) => {
  return (
    <div className="space-y-6">
      <h1 className="text-2xl font-bold">{t.models.title}</h1>

      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {models.map((m) => {
          const isLiveSelected = settings.live_model === m.id;
          const isTextSelected = settings.text_model === m.id;
          const blocked = settings.billing_tier === 'free_only' && !m.free_tier_available;

          return (
            <div
              key={m.id}
              className={`echo-surface border rounded-xl p-5 space-y-3 ${
                isLiveSelected || isTextSelected ? 'border-indigo-500/60' : ''
              }`}
            >
              <div className="flex items-start justify-between gap-2">
                <div>
                  <h2 className="font-semibold">{m.display_name}</h2>
                  <div className="text-xs echo-text-muted font-mono">{m.id}</div>
                </div>
                {blocked && (
                  <span className="text-xs px-2 py-1 rounded bg-amber-500/15 text-amber-300 flex items-center gap-1">
                    <Lock className="w-3 h-3" />
                    {t.models.blockedFreeOnly}
                  </span>
                )}
              </div>

              <p className="text-xs echo-text-muted leading-relaxed">{m.notes}</p>

              <div className="flex flex-wrap gap-1.5">
                {m.supports_live_api && (
                  <span className="text-[11px] px-2 py-0.5 rounded bg-indigo-500/20 text-indigo-300">
                    {t.models.liveApi}
                  </span>
                )}
                {m.supports_text_endpoint && (
                  <span className="text-[11px] px-2 py-0.5 rounded bg-violet-500/20 text-violet-300">
                    {t.models.textRest}
                  </span>
                )}
                {m.supports_vision && (
                  <span className="text-[11px] px-2 py-0.5 rounded bg-sky-500/20 text-sky-300">
                    {t.models.vision}
                  </span>
                )}
                {m.supports_thinking && (
                  <span className="text-[11px] px-2 py-0.5 rounded bg-fuchsia-500/20 text-fuchsia-300">
                    {t.models.thinking}
                  </span>
                )}
                {m.free_tier_available && (
                  <span className="text-[11px] px-2 py-0.5 rounded bg-emerald-500/20 text-emerald-300">
                    {t.models.freeTier}
                  </span>
                )}
                {m.deprecated && (
                  <span className="text-[11px] px-2 py-0.5 rounded bg-rose-500/20 text-rose-300">
                    {t.models.deprecated}
                  </span>
                )}
              </div>

              <div className="flex gap-2 pt-2">
                {m.supports_live_api && (
                  <button
                    disabled={blocked}
                    onClick={() => onUpdateSettings({ ...settings, live_model: m.id })}
                    className={`px-3 py-1.5 rounded-lg text-xs font-medium flex items-center gap-1 disabled:opacity-40 ${
                      isLiveSelected
                        ? 'bg-indigo-600 text-white'
                        : 'echo-surface-elevated border hover:border-indigo-500/50'
                    }`}
                  >
                    {isLiveSelected && <Check className="w-3.5 h-3.5" />}
                    {isLiveSelected ? t.models.activeLive : t.models.selectLive}
                  </button>
                )}
                {m.supports_text_endpoint && (
                  <button
                    disabled={blocked}
                    onClick={() => onUpdateSettings({ ...settings, text_model: m.id })}
                    className={`px-3 py-1.5 rounded-lg text-xs font-medium flex items-center gap-1 disabled:opacity-40 ${
                      isTextSelected
                        ? 'bg-violet-600 text-white'
                        : 'echo-surface-elevated border hover:border-violet-500/50'
                    }`}
                  >
                    {isTextSelected && <Check className="w-3.5 h-3.5" />}
                    {isTextSelected ? t.models.activeText : t.models.selectText}
                  </button>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
};
