import React, { useEffect, useState } from 'react';
import {
  ChevronLeft,
  ChevronRight,
  Copy,
  Check,
  Maximize2,
  Minimize2,
  Pause,
  Play,
  Square,
  Zap,
} from 'lucide-react';
import type { TranslationDict } from '../i18n';
import { echoApi } from '../lib/tauri';
import type { AppSettings, OverlaySettings, SessionState } from '../types/echo';
import { MarkdownRenderer } from './MarkdownRenderer';

interface OverlayWindowProps {
  settings: AppSettings;
  sessionState: SessionState;
  answers: { id: string; text: string }[];
  streamingText: string;
  t: TranslationDict;
  onStart: () => void;
  onPauseResume: () => void;
  onStop: () => void;
  onAnswerNow: () => void;
}

export const OverlayWindow: React.FC<OverlayWindowProps> = ({
  settings,
  sessionState,
  answers,
  streamingText,
  t,
  onStart,
  onPauseResume,
  onStop,
  onAnswerNow,
}) => {
  const [overlay, setOverlay] = useState<OverlaySettings>(settings.overlay);
  const [index, setIndex] = useState(0);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    document.documentElement.classList.add('overlay-mode');
    return () => document.documentElement.classList.remove('overlay-mode');
  }, []);

  useEffect(() => {
    if (answers.length > 0) {
      setIndex(answers.length - 1);
    }
  }, [answers.length]);

  const activeContent =
    streamingText || (answers.length > 0 ? answers[Math.min(index, answers.length - 1)].text : '');

  const isListening =
    sessionState === 'listening' || sessionState === 'processing' || sessionState === 'responding';

  const updateOverlay = async (patch: Partial<OverlaySettings>) => {
    const next = { ...overlay, ...patch };
    setOverlay(next);
    await echoApi.updateOverlaySettings(next).catch(() => undefined);
  };

  const handleCopy = async () => {
    if (!activeContent) return;
    await navigator.clipboard.writeText(activeContent);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <div
      className="h-screen w-screen flex flex-col rounded-xl border border-indigo-500/30 overflow-hidden shadow-2xl text-[var(--text-primary)]"
      style={{
        backgroundColor: `rgba(13, 15, 19, ${overlay.opacity})`,
        fontSize: `${overlay.font_size_px}px`,
      }}
    >
      <div
        data-tauri-drag-region
        className="flex items-center justify-between px-3 py-2 bg-black/30 border-b border-white/10 cursor-move select-none"
      >
        <div className="flex items-center gap-2 pointer-events-none">
          <span
            className={`w-2.5 h-2.5 rounded-full ${
              isListening ? 'bg-emerald-400 animate-pulse' : 'bg-slate-500'
            }`}
          />
          <span className="text-xs font-semibold tracking-wide">{t.overlay.title}</span>
          <span className="text-[11px] text-slate-400">{t.states[sessionState]}</span>
        </div>
        <div className="flex items-center gap-1.5">
          <input
            type="range"
            min={0.5}
            max={1}
            step={0.05}
            value={overlay.opacity}
            onChange={(e) => updateOverlay({ opacity: Number(e.target.value) })}
            title={t.settings.opacity}
            className="w-14 accent-indigo-500"
          />
          <button
            onClick={() => updateOverlay({ font_size_px: Math.max(11, overlay.font_size_px - 1) })}
            className="px-1.5 py-0.5 text-[11px] rounded bg-white/10 hover:bg-white/20"
            title="Decrease font"
          >
            A-
          </button>
          <button
            onClick={() => updateOverlay({ font_size_px: Math.min(22, overlay.font_size_px + 1) })}
            className="px-1.5 py-0.5 text-[11px] rounded bg-white/10 hover:bg-white/20"
            title="Increase font"
          >
            A+
          </button>
          <button
            onClick={() => updateOverlay({ collapsed: !overlay.collapsed })}
            className="p-1 rounded hover:bg-white/15"
            title={overlay.collapsed ? t.overlay.expand : t.overlay.collapse}
          >
            {overlay.collapsed ? <Maximize2 className="w-3.5 h-3.5" /> : <Minimize2 className="w-3.5 h-3.5" />}
          </button>
        </div>
      </div>

      {!overlay.collapsed && (
        <>
          <div className="flex-1 overflow-y-auto p-3.5">
            {activeContent ? (
              <MarkdownRenderer content={activeContent} />
            ) : (
              <div className="text-xs text-slate-400 italic">{t.overlay.noAnswers}</div>
            )}
          </div>

          <div className="flex items-center justify-between px-3 py-2 bg-black/25 border-t border-white/10">
            <div className="flex items-center gap-1">
              {sessionState === 'idle' || sessionState === 'stopped' ? (
                <button
                  onClick={onStart}
                  className="p-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white"
                  title={t.live.start}
                >
                  <Play className="w-3.5 h-3.5" />
                </button>
              ) : (
                <>
                  <button
                    onClick={onPauseResume}
                    className="p-1.5 rounded-lg bg-white/10 hover:bg-white/20"
                    title={sessionState === 'paused' ? t.live.resume : t.live.pause}
                  >
                    {sessionState === 'paused' ? <Play className="w-3.5 h-3.5" /> : <Pause className="w-3.5 h-3.5" />}
                  </button>
                  <button
                    onClick={onStop}
                    className="p-1.5 rounded-lg bg-rose-600/80 hover:bg-rose-500 text-white"
                    title={t.live.stop}
                  >
                    <Square className="w-3.5 h-3.5" />
                  </button>
                </>
              )}
              <button
                onClick={onAnswerNow}
                className="px-2 py-1 rounded-lg bg-violet-600/80 hover:bg-violet-500 text-white text-xs flex items-center gap-1"
                title={t.live.answerNow}
              >
                <Zap className="w-3 h-3" />
                {t.live.answerNow}
              </button>
            </div>

            <div className="flex items-center gap-1">
              <button
                onClick={() => setIndex((i) => Math.max(0, i - 1))}
                disabled={index <= 0}
                className="p-1 rounded hover:bg-white/10 disabled:opacity-30"
                title={t.overlay.prev}
              >
                <ChevronLeft className="w-3.5 h-3.5" />
              </button>
              <span className="text-[11px] text-slate-400">
                {answers.length > 0 ? `${index + 1}/${answers.length}` : '0/0'}
              </span>
              <button
                onClick={() => setIndex((i) => Math.min(answers.length - 1, i + 1))}
                disabled={index >= answers.length - 1}
                className="p-1 rounded hover:bg-white/10 disabled:opacity-30"
                title={t.overlay.next}
              >
                <ChevronRight className="w-3.5 h-3.5" />
              </button>
              <button
                onClick={handleCopy}
                disabled={!activeContent}
                className="p-1.5 rounded hover:bg-white/10 disabled:opacity-30"
                title={t.common.copy}
              >
                {copied ? <Check className="w-3.5 h-3.5 text-emerald-400" /> : <Copy className="w-3.5 h-3.5" />}
              </button>
            </div>
          </div>
        </>
      )}
    </div>
  );
};
