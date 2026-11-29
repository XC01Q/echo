import React, { useEffect, useState } from 'react';
import {
  AlertTriangle,
  Camera,
  Check,
  Copy,
  Pause,
  Play,
  RefreshCw,
  Send,
  Shield,
  Square,
  Trash2,
  Zap,
} from 'lucide-react';
import type { TranslationDict } from '../i18n';
import {
  canProviderUseNativeAudio,
  canProviderUseVision,
  canSendImagesInCurrentMode,
  echoApi,
} from '../lib/tauri';
import type { AppSettings, ProviderSummary, SessionState, UsageSnapshot } from '../types/echo';
import { AudioMeter, type AudioMeterLevel } from '../components/AudioMeter';
import { MarkdownRenderer } from '../components/MarkdownRenderer';
import { CapabilityBadges } from './ProvidersView';

export interface LiveTurnItem {
  id: string;
  question: string | null;
  answer: string;
}

interface LiveSessionViewProps {
  settings: AppSettings;
  providers: ProviderSummary[];
  sessionState: SessionState;
  levelRef: React.MutableRefObject<AudioMeterLevel>;
  inputTranscript: string;
  detectedQuestion: string | null;
  streamingAnswer: string;
  turns: LiveTurnItem[];
  startedAtMs: number | null;
  usage: UsageSnapshot;
  t: TranslationDict;
  onStart: () => void;
  onPauseResume: () => void;
  onStop: () => void;
  onAnswerNow: () => void;
  onClearContext: () => void;
  onSendQuery: (query: string) => void;
}

export const LiveSessionView: React.FC<LiveSessionViewProps> = ({
  settings,
  providers,
  sessionState,
  levelRef,
  inputTranscript,
  detectedQuestion,
  streamingAnswer,
  turns,
  startedAtMs,
  usage,
  t,
  onStart,
  onPauseResume,
  onStop,
  onAnswerNow,
  onClearContext,
  onSendQuery,
}) => {
  const [queryText, setQueryText] = useState('');
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [elapsedSec, setElapsedSec] = useState(0);
  const [captureNote, setCaptureNote] = useState<string | null>(null);

  const activeLlmProvider =
    providers.find((p) => p.config.id === settings.active_llm_provider_id) ??
    providers.find((p) => p.config.id === 'default-gemini') ??
    null;
  const activeVisionProvider =
    providers.find((p) => p.config.id === settings.active_vision_provider_id) ??
    activeLlmProvider;
  const visionSupported = canProviderUseVision(activeVisionProvider);
  const canSendImages = canSendImagesInCurrentMode(settings, activeVisionProvider);
  const hybridImageGated =
    settings.processing_mode === 'hybrid' && !settings.local_stt.hybrid_send_images;
  const offlineMode = settings.processing_mode === 'offline';
  const nativeAudioSupported = canProviderUseNativeAudio(activeLlmProvider);
  const sttEngineLabel =
    settings.active_stt_engine === 'whisper_server'
      ? t.providers.sttWhisperServer
      : settings.active_stt_engine === 'whisper_cli'
        ? t.providers.sttWhisperCli
        : t.providers.sttGeminiLive;
  const privacyBadge =
    offlineMode
      ? settings.offline_settings.strict_offline
        ? t.providers.privacyOfflineBadge
        : t.providers.offlineLocalBadge
      : settings.processing_mode === 'hybrid'
        ? t.providers.privacyHybridBadge
        : t.providers.privacyCloudBadge;

  const isRunning =
    sessionState !== 'idle' && sessionState !== 'stopped' && sessionState !== 'error';

  useEffect(() => {
    if (!startedAtMs || !isRunning) {
      setElapsedSec(0);
      return;
    }
    const timer = setInterval(() => {
      setElapsedSec(Math.floor((Date.now() - startedAtMs) / 1000));
    }, 1000);
    return () => clearInterval(timer);
  }, [startedAtMs, isRunning]);

  const formatDuration = (sec: number) => {
    const m = Math.floor(sec / 60);
    const s = sec % 60;
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  };

  const handleCopy = async (id: string, text: string) => {
    await navigator.clipboard.writeText(text);
    setCopiedId(id);
    setTimeout(() => setCopiedId(null), 1500);
  };

  const handleSend = (e: React.FormEvent) => {
    e.preventDefault();
    if (!queryText.trim()) return;
    onSendQuery(queryText.trim());
    setQueryText('');
  };

  const latestAnswer = streamingAnswer || (turns.length > 0 ? turns[turns.length - 1].answer : '');

  return (
    <div className="space-y-4">
      <div className="echo-surface border rounded-xl p-4 flex flex-wrap items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <div
            className={`px-3 py-1.5 rounded-full text-xs font-medium flex items-center gap-2 border ${
              isRunning
                ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
                : 'echo-surface-elevated echo-text-muted'
            }`}
          >
            <span
              className={`w-2 h-2 rounded-full ${isRunning ? 'bg-emerald-400 animate-pulse' : 'bg-slate-500'}`}
            />
            {isRunning ? t.live.captureActive : t.live.captureIdle} · {t.states[sessionState]}
          </div>
          <span className="text-xs echo-text-muted">
            {t.live.duration}: {formatDuration(elapsedSec)}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {!isRunning ? (
            <button
              onClick={onStart}
              className="px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-sm font-medium flex items-center gap-1.5"
            >
              <Play className="w-4 h-4" />
              {t.live.start}
            </button>
          ) : (
            <>
              <button
                onClick={onPauseResume}
                className="px-3 py-2 rounded-lg echo-surface-elevated border text-sm flex items-center gap-1.5"
              >
                {sessionState === 'paused' ? <Play className="w-4 h-4" /> : <Pause className="w-4 h-4" />}
                {sessionState === 'paused' ? t.live.resume : t.live.pause}
              </button>
              <button
                onClick={onStop}
                className="px-3 py-2 rounded-lg bg-rose-600 hover:bg-rose-500 text-white text-sm flex items-center gap-1.5"
              >
                <Square className="w-4 h-4" />
                {t.live.stop}
              </button>
            </>
          )}
          <button
            onClick={onAnswerNow}
            className="px-3 py-2 rounded-lg bg-violet-600 hover:bg-violet-500 text-white text-sm flex items-center gap-1.5"
          >
            <Zap className="w-4 h-4" />
            {t.live.answerNow}
          </button>
          <button
            onClick={() =>
              echoApi
                .captureScreenNow()
                .then((res) => setCaptureNote(`${res.width}x${res.height}`))
                .catch(() => undefined)
            }
            disabled={!canSendImages}
            title={
              offlineMode
                ? t.providers.offlineVisionDisabledHint
                : hybridImageGated
                  ? t.providers.hybridImageGatedHint
                  : !visionSupported
                    ? t.providers.visionDisabledHint
                    : undefined
            }
            className="px-3 py-2 rounded-lg echo-surface-elevated border text-sm flex items-center gap-1.5 disabled:opacity-40 disabled:cursor-not-allowed"
          >
            <Camera className="w-4 h-4" />
            {t.providers.capVision}
          </button>
          <button
            onClick={onClearContext}
            className="px-3 py-2 rounded-lg echo-surface-elevated border text-sm flex items-center gap-1.5 echo-text-muted hover:text-[var(--text-primary)]"
          >
            <Trash2 className="w-4 h-4" />
            {t.live.clearContext}
          </button>
        </div>
      </div>

      <div className="echo-surface border rounded-xl p-4 space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs echo-text-muted">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-medium text-[var(--text-primary)]">
              {settings.processing_mode === 'hybrid' || offlineMode
                ? `${sttEngineLabel} (${settings.local_stt.model_id}) → ${activeLlmProvider ? `${activeLlmProvider.config.name} · ${activeLlmProvider.config.default_model}` : settings.offline_settings.active_llm_model_id ?? settings.text_model}`
                : activeLlmProvider
                  ? `${activeLlmProvider.config.name} · ${activeLlmProvider.config.default_model}`
                  : settings.live_model}
            </span>
            <span
              className={`px-2 py-0.5 rounded-full border flex items-center gap-1 ${
                offlineMode
                  ? 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30'
                  : settings.processing_mode === 'hybrid'
                    ? 'bg-indigo-500/15 text-indigo-300 border-indigo-500/30'
                    : 'echo-surface-elevated'
              }`}
            >
              <Shield className="w-3 h-3 text-emerald-400" />
              {privacyBadge}
            </span>
            {captureNote && <span className="text-indigo-300">({captureNote})</span>}
          </div>
          <span>
            {t.live.quotaBar}: {usage.requests_count}/{settings.usage_limits.max_daily_requests} req ·{' '}
            {usage.total_tokens} tok
          </span>
        </div>
        {activeLlmProvider && <CapabilityBadges capabilities={activeLlmProvider.capabilities} t={t} />}
        {offlineMode && (
          <div className="text-xs text-emerald-300 flex items-center gap-1.5">
            <Shield className="w-3.5 h-3.5 shrink-0" />
            <span>{t.providers.offlinePrivacyBanner}</span>
          </div>
        )}
        {hybridImageGated && (
          <div className="text-xs text-emerald-300 flex items-center gap-1.5">
            <Shield className="w-3.5 h-3.5 shrink-0" />
            <span>{t.providers.hybridImageGatedHint}</span>
          </div>
        )}
        {!offlineMode && !hybridImageGated && !visionSupported && (
          <div className="text-xs text-amber-300 flex items-center gap-1.5">
            <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
            <span>{t.providers.visionDisabledHint}</span>
          </div>
        )}
        {settings.processing_mode === 'cloud' && activeLlmProvider && !nativeAudioSupported && (
          <div className="text-xs text-amber-300 flex items-center gap-1.5">
            <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
            <span>{t.providers.nonNativeAudioHint}</span>
          </div>
        )}
        <AudioMeter levelRef={levelRef} reducedPowerMode={settings.reduced_power_mode} height={36} />
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <div className="space-y-4">
          <div className="echo-surface border rounded-xl p-4 space-y-2 min-h-[140px]">
            <h2 className="text-xs font-semibold uppercase tracking-wider echo-text-muted">
              {t.live.inputTranscript}
            </h2>
            <p className="text-sm whitespace-pre-wrap">
              {inputTranscript || <span className="echo-text-muted italic">{t.live.noTranscriptYet}</span>}
            </p>
          </div>

          {detectedQuestion && (
            <div className="echo-surface-elevated border border-indigo-500/30 rounded-xl p-4 space-y-1">
              <div className="text-xs font-semibold text-indigo-400">{t.live.detectedQuestion}</div>
              <div className="text-sm font-medium">{detectedQuestion}</div>
            </div>
          )}

          <form onSubmit={handleSend} className="flex gap-2">
            <input
              type="text"
              value={queryText}
              onChange={(e) => setQueryText(e.target.value)}
              placeholder={t.live.askPlaceholder}
              className="flex-1 px-3 py-2 rounded-xl echo-surface border text-sm focus:outline-none focus:border-indigo-500"
            />
            <button
              type="submit"
              disabled={!queryText.trim()}
              className="px-4 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white text-sm flex items-center gap-1.5"
            >
              <Send className="w-4 h-4" />
              {t.live.send}
            </button>
          </form>
        </div>

        <div className="echo-surface border rounded-xl p-4 flex flex-col justify-between min-h-[260px] space-y-3">
          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <h2 className="text-xs font-semibold uppercase tracking-wider echo-text-muted">
                {t.live.streamingAnswer}
              </h2>
              {latestAnswer && (
                <button
                  onClick={() => handleCopy('latest', latestAnswer)}
                  className="text-xs px-2 py-1 rounded echo-surface-elevated border flex items-center gap-1"
                >
                  {copiedId === 'latest' ? <Check className="w-3 h-3 text-emerald-400" /> : <Copy className="w-3 h-3" />}
                  {copiedId === 'latest' ? t.common.copied : t.common.copy}
                </button>
              )}
            </div>
            {latestAnswer ? (
              <MarkdownRenderer content={latestAnswer} />
            ) : (
              <div className="text-sm echo-text-muted italic py-8">{t.live.noAnswerYet}</div>
            )}
          </div>

          {latestAnswer && (
            <div className="flex flex-wrap gap-2 pt-3 border-t border-[var(--border-subtle)]">
              <button
                onClick={() => onSendQuery('Explain the previous answer in more detail.')}
                className="text-xs px-2.5 py-1.5 rounded-lg echo-surface-elevated border hover:border-indigo-500/50"
              >
                {t.live.explainMore}
              </button>
              <button
                onClick={() => setQueryText('Follow-up: ')}
                className="text-xs px-2.5 py-1.5 rounded-lg echo-surface-elevated border hover:border-indigo-500/50"
              >
                {t.live.followUp}
              </button>
              <button
                onClick={onAnswerNow}
                className="text-xs px-2.5 py-1.5 rounded-lg echo-surface-elevated border hover:border-indigo-500/50 flex items-center gap-1"
              >
                <RefreshCw className="w-3 h-3" />
                {t.live.regenerate}
              </button>
            </div>
          )}
        </div>
      </div>

      {turns.length > 0 && (
        <div className="echo-surface border rounded-xl p-4 space-y-3">
          <h2 className="text-xs font-semibold uppercase tracking-wider echo-text-muted">
            {t.live.turnHistory} ({turns.length})
          </h2>
          <div className="space-y-3 max-h-64 overflow-y-auto pr-1">
            {turns.map((turn) => (
              <div key={turn.id} className="p-3 rounded-lg echo-surface-elevated border space-y-1.5">
                {turn.question && (
                  <div className="text-xs font-semibold text-indigo-400">{turn.question}</div>
                )}
                <MarkdownRenderer content={turn.answer} />
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
};
