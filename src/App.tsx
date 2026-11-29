import React, { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import {
  Activity,
  BarChart3,
  BookOpen,
  Cpu,
  HardDrive,
  History,
  Layers,
  LayoutDashboard,
  Plug,
  Radio,
  Settings as SettingsIcon,
  Sparkles,
} from 'lucide-react';
import { getTranslator } from './i18n';
import { echoApi, isTauriRuntime } from './lib/tauri';
import type {
  ApiKeyStatus,
  AppSettings,
  LiveEvent,
  ModelInfo,
  ProviderSummary,
  ProviderUsageSnapshot,
  SessionRecord,
  SessionState,
  UsageSnapshot,
} from './types/echo';
import type { AudioMeterLevel } from './components/AudioMeter';
import { OnboardingWizard } from './components/OnboardingWizard';
import { OverlayWindow } from './components/OverlayWindow';
import { DashboardView } from './views/DashboardView';
import { LiveSessionView, type LiveTurnItem } from './views/LiveSessionView';
import { HistoryView } from './views/HistoryView';
import { KnowledgeBaseView } from './views/KnowledgeBaseView';
import { LocalModelsView } from './views/LocalModelsView';
import { ModelsView } from './views/ModelsView';
import { ProvidersView } from './views/ProvidersView';
import { UsageView } from './views/UsageView';
import { SettingsView } from './views/SettingsView';
import { DiagnosticsView } from './views/DiagnosticsView';

type NavTab =
  | 'dashboard'
  | 'live'
  | 'history'
  | 'knowledge'
  | 'models'
  | 'local_models'
  | 'providers'
  | 'usage'
  | 'settings'
  | 'diagnostics';

export const App: React.FC = () => {
  const [isOverlayRoute, setIsOverlayRoute] = useState(
    () => typeof window !== 'undefined' && window.location.hash === '#overlay'
  );
  const [activeTab, setActiveTab] = useState<NavTab>('dashboard');
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [keyStatus, setKeyStatus] = useState<ApiKeyStatus>({ configured: false, masked: null });
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [providers, setProviders] = useState<ProviderSummary[]>([]);
  const [providerUsage, setProviderUsage] = useState<ProviderUsageSnapshot[]>([]);
  const [usage, setUsage] = useState<UsageSnapshot>({
    billing_tier: 'free_only',
    sessions_count: 0,
    audio_seconds_sent: 0,
    image_frames_sent: 0,
    requests_count: 0,
    prompt_tokens: 0,
    response_tokens: 0,
    total_tokens: 0,
    estimated_cost_usd: 0,
    is_local_estimate: true,
    limit_warning: null,
  });
  const [sessions, setSessions] = useState<SessionRecord[]>([]);
  const [showOnboarding, setShowOnboarding] = useState(false);

  // Live session state
  const [sessionState, setSessionState] = useState<SessionState>('idle');
  const [inputTranscript, setInputTranscript] = useState('');
  const [detectedQuestion, setDetectedQuestion] = useState<string | null>(null);
  const [streamingAnswer, setStreamingAnswer] = useState('');
  const [turns, setTurns] = useState<LiveTurnItem[]>([]);
  const [startedAtMs, setStartedAtMs] = useState<number | null>(null);
  const [bannerError, setBannerError] = useState<string | null>(null);
  const levelRef = useRef<AudioMeterLevel>({ rms: 0, peak: 0, active: false });
  const detectedQuestionRef = useRef<string | null>(null);
  const sessionStartMsRef = useRef<number | null>(null);
  const sessionStateRef = useRef<SessionState>('idle');

  useEffect(() => {
    const onHash = () => setIsOverlayRoute(window.location.hash === '#overlay');
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  }, []);

  const refreshData = async () => {
    const [s, ks, m, u, sess, provs, pUsage] = await Promise.all([
      echoApi.getSettings(),
      echoApi.getApiKeyStatus(),
      echoApi.listModels(),
      echoApi.getUsageSnapshot(),
      echoApi.listSessions(),
      echoApi.listProviders(),
      echoApi.getProviderUsage(),
    ]);
    setSettings(s);
    setKeyStatus(ks);
    setModels(m);
    setUsage(u);
    setSessions(sess);
    setProviders(provs);
    setProviderUsage(pUsage);
    if (!s.onboarding_completed && window.location.hash !== '#overlay') {
      setShowOnboarding(true);
    }
  };

  useEffect(() => {
    refreshData().catch((err) => setBannerError(String(err)));
  }, []);

  useEffect(() => {
    if (!settings) return;
    const html = document.documentElement;
    if (settings.theme === 'light') {
      html.classList.remove('dark');
      html.classList.add('light');
    } else {
      html.classList.remove('light');
      html.classList.add('dark');
    }
  }, [settings?.theme]);

  const handleUpdateSettings = async (next: AppSettings) => {
    const saved = await echoApi.updateSettings(next);
    setSettings(saved);
  };

  const handleLiveEvent = useCallback((ev: LiveEvent) => {
    switch (ev.type) {
      case 'audio_level':
        levelRef.current = { rms: ev.rms, peak: ev.peak, active: ev.active };
        break;
      case 'state_changed':
        sessionStateRef.current = ev.state;
        setSessionState(ev.state);
        if (ev.state === 'listening' && !sessionStartMsRef.current) {
          const now = Date.now();
          sessionStartMsRef.current = now;
          setStartedAtMs(now);
        }
        if (ev.state === 'stopped' || ev.state === 'idle') {
          levelRef.current = { rms: 0, peak: 0, active: false };
          sessionStartMsRef.current = null;
          setStartedAtMs(null);
          echoApi.listSessions().then(setSessions).catch(() => undefined);
        }
        break;
      case 'input_transcript':
        setInputTranscript((prev) => (ev.is_final ? `${prev} ${ev.text}`.trim() : ev.text));
        break;
      case 'question_detected':
        detectedQuestionRef.current = ev.question;
        setDetectedQuestion(ev.question);
        break;
      case 'output_transcript_delta':
        setStreamingAnswer((prev) => prev + ev.delta);
        break;
      case 'output_turn_complete': {
        setStreamingAnswer('');
        const q = detectedQuestionRef.current;
        setTurns((prev) => [...prev, { id: ev.turn_id, question: q, answer: ev.full_text }]);
        break;
      }
      case 'interrupted':
        setStreamingAnswer('');
        break;
      case 'usage_update':
        setUsage(ev.snapshot);
        break;
      case 'error':
        setBannerError(`${ev.error.code}: ${ev.error.message}`);
        break;
      case 'warning':
        setBannerError(`${ev.code}: ${ev.message}`);
        break;
      default:
        break;
    }
  }, []);

  const handleStartLive = useCallback(async () => {
    try {
      setBannerError(null);
      const now = Date.now();
      sessionStartMsRef.current = now;
      setStartedAtMs(now);
      setActiveTab('live');
      await echoApi.startLiveSession(handleLiveEvent);
    } catch (err) {
      setBannerError(err instanceof Error ? err.message : String(err));
    }
  }, [handleLiveEvent]);

  const handlePauseResume = useCallback(async () => {
    try {
      if (sessionStateRef.current === 'paused') {
        await echoApi.resumeSession();
      } else {
        await echoApi.pauseSession();
      }
    } catch (err) {
      setBannerError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const handleStopLive = useCallback(async () => {
    try {
      await echoApi.stopSession();
      sessionStartMsRef.current = null;
      setStartedAtMs(null);
    } catch (err) {
      setBannerError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const handleAnswerNow = useCallback(async () => {
    try {
      setBannerError(null);
      await echoApi.answerNow();
    } catch (err) {
      setBannerError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const handleClearContext = useCallback(async () => {
    try {
      await echoApi.clearContext();
      setInputTranscript('');
      detectedQuestionRef.current = null;
      setDetectedQuestion(null);
      setStreamingAnswer('');
      setTurns([]);
    } catch (err) {
      setBannerError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const handleSendQuery = useCallback(async (q: string) => {
    try {
      setBannerError(null);
      await echoApi.sendTextQuery(q);
    } catch (err) {
      setBannerError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    const unlisteners: (() => void)[] = [];

    const register = async () => {
      const u1 = await listen<LiveEvent>('echo://live-event', (e) => {
        if (active) handleLiveEvent(e.payload);
      });
      if (active) {
        unlisteners.push(u1);
      } else {
        u1();
      }
      if (!isOverlayRoute) {
        const u2 = await listen('echo://shortcut-toggle-listening', () => {
          if (!active) return;
          const st = sessionStateRef.current;
          if (st === 'idle' || st === 'stopped' || st === 'error') {
            handleStartLive();
          } else {
            handleStopLive();
          }
        });
        const u3 = await listen('echo://shortcut-answer-now', () => {
          if (active) handleAnswerNow();
        });
        if (active) {
          unlisteners.push(u2, u3);
        } else {
          u2();
          u3();
        }
      }
    };

    register().catch(() => undefined);
    return () => {
      active = false;
      unlisteners.forEach((fn) => fn());
    };
  }, [handleAnswerNow, handleLiveEvent, handleStartLive, handleStopLive, isOverlayRoute]);

  if (!settings) {
    return (
      <div className="h-screen flex items-center justify-center text-sm echo-text-muted">
        Loading Echo AI...
      </div>
    );
  }

  const t = getTranslator(settings.ui_language);

  if (isOverlayRoute) {
    return (
      <OverlayWindow
        settings={settings}
        sessionState={sessionState}
        answers={turns.map((item) => ({ id: item.id, text: item.answer }))}
        streamingText={streamingAnswer}
        t={t}
        onStart={handleStartLive}
        onPauseResume={handlePauseResume}
        onStop={handleStopLive}
        onAnswerNow={handleAnswerNow}
      />
    );
  }

  const navItems: { id: NavTab; label: string; icon: React.ReactNode }[] = [
    { id: 'dashboard', label: t.nav.dashboard, icon: <LayoutDashboard className="w-4 h-4" /> },
    { id: 'live', label: t.nav.live, icon: <Radio className="w-4 h-4" /> },
    { id: 'history', label: t.nav.history, icon: <History className="w-4 h-4" /> },
    { id: 'knowledge', label: t.nav.knowledge, icon: <BookOpen className="w-4 h-4" /> },
    { id: 'models', label: t.nav.models, icon: <Cpu className="w-4 h-4" /> },
    { id: 'local_models', label: t.nav.localModels, icon: <HardDrive className="w-4 h-4" /> },
    { id: 'providers', label: t.nav.providers, icon: <Plug className="w-4 h-4" /> },
    { id: 'usage', label: t.nav.usage, icon: <BarChart3 className="w-4 h-4" /> },
    { id: 'settings', label: t.nav.settings, icon: <SettingsIcon className="w-4 h-4" /> },
    { id: 'diagnostics', label: t.nav.diagnostics, icon: <Activity className="w-4 h-4" /> },
  ];

  return (
    <div className="min-h-screen flex bg-[var(--bg-primary)] text-[var(--text-primary)]">
      <aside className="w-60 shrink-0 echo-surface border-r flex flex-col justify-between p-4">
        <div className="space-y-6">
          <div className="flex items-center gap-2.5 px-2">
            <div className="w-8 h-8 rounded-lg bg-gradient-to-br from-indigo-500 to-violet-600 flex items-center justify-center text-white font-bold">
              E
            </div>
            <div>
              <div className="font-bold text-sm">{t.app.name}</div>
              <div className="text-[11px] echo-text-muted">{t.states[sessionState]}</div>
            </div>
          </div>

          <nav className="space-y-1">
            {navItems.map((item) => (
              <button
                key={item.id}
                onClick={() => setActiveTab(item.id)}
                className={`w-full flex items-center gap-2.5 px-3 py-2 rounded-lg text-sm font-medium transition ${
                  activeTab === item.id
                    ? 'bg-indigo-600/20 text-indigo-300 border border-indigo-500/30'
                    : 'echo-text-muted hover:bg-white/5 hover:text-[var(--text-primary)]'
                }`}
              >
                {item.icon}
                {item.label}
              </button>
            ))}
          </nav>
        </div>

        <div className="space-y-2 pt-4 border-t border-[var(--border-subtle)]">
          <button
            onClick={() => echoApi.toggleOverlay()}
            className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-xs font-medium flex items-center gap-2 hover:border-indigo-500/50"
          >
            <Layers className="w-3.5 h-3.5 text-indigo-400" />
            {t.app.openOverlay}
          </button>
          <button
            onClick={() => setShowOnboarding(true)}
            className="w-full px-3 py-2 rounded-lg echo-surface-elevated border text-xs font-medium flex items-center gap-2 hover:border-indigo-500/50"
          >
            <Sparkles className="w-3.5 h-3.5 text-violet-400" />
            {t.app.onboarding}
          </button>
        </div>
      </aside>

      <main className="flex-1 p-6 overflow-y-auto space-y-4">
        {!isTauriRuntime() && (
          <div className="px-4 py-2 rounded-xl bg-indigo-500/10 border border-indigo-500/30 text-xs text-indigo-300">
            {t.app.previewBanner}
          </div>
        )}
        {bannerError && (
          <div className="px-4 py-2.5 rounded-xl bg-rose-500/15 border border-rose-500/30 text-xs text-rose-300 flex items-center justify-between">
            <span>{bannerError}</span>
            <button onClick={() => setBannerError(null)} className="underline">
              {t.common.close}
            </button>
          </div>
        )}

        {activeTab === 'dashboard' && (
          <DashboardView
            settings={settings}
            keyStatus={keyStatus}
            usage={usage}
            sessions={sessions}
            providers={providers}
            t={t}
            onStartListening={handleStartLive}
            onNavigate={(tab) => setActiveTab(tab)}
          />
        )}
        {activeTab === 'live' && (
          <LiveSessionView
            settings={settings}
            providers={providers}
            sessionState={sessionState}
            levelRef={levelRef}
            inputTranscript={inputTranscript}
            detectedQuestion={detectedQuestion}
            streamingAnswer={streamingAnswer}
            turns={turns}
            startedAtMs={startedAtMs}
            usage={usage}
            t={t}
            onStart={handleStartLive}
            onPauseResume={handlePauseResume}
            onStop={handleStopLive}
            onAnswerNow={handleAnswerNow}
            onClearContext={handleClearContext}
            onSendQuery={handleSendQuery}
          />
        )}
        {activeTab === 'history' && (
          <HistoryView
            sessions={sessions}
            t={t}
            onRefresh={() => echoApi.listSessions().then(setSessions).catch(() => undefined)}
          />
        )}
        {activeTab === 'knowledge' && (
          <KnowledgeBaseView
            settings={settings}
            t={t}
            onUpdateSettings={handleUpdateSettings}
          />
        )}
        {activeTab === 'models' && (
          <ModelsView
            settings={settings}
            models={models}
            t={t}
            onUpdateSettings={handleUpdateSettings}
          />
        )}
        {activeTab === 'local_models' && (
          <LocalModelsView
            settings={settings}
            t={t}
            onUpdateSettings={handleUpdateSettings}
          />
        )}
        {activeTab === 'providers' && (
          <ProvidersView
            settings={settings}
            providers={providers}
            t={t}
            onUpdateSettings={handleUpdateSettings}
            onProvidersChanged={setProviders}
          />
        )}
        {activeTab === 'usage' && (
          <UsageView
            settings={settings}
            usage={usage}
            providerUsage={providerUsage}
            t={t}
            onUpdateSettings={handleUpdateSettings}
            onResetUsage={async () => {
              const next = await echoApi.resetDailyUsage();
              setUsage(next);
              const nextProv = await echoApi.getProviderUsage();
              setProviderUsage(nextProv);
            }}
          />
        )}
        {activeTab === 'settings' && (
          <SettingsView
            settings={settings}
            keyStatus={keyStatus}
            providers={providers}
            t={t}
            onUpdateSettings={handleUpdateSettings}
            onKeyStatusChange={setKeyStatus}
          />
        )}
        {activeTab === 'diagnostics' && <DiagnosticsView t={t} />}
      </main>

      {showOnboarding && (
        <OnboardingWizard
          settings={settings}
          models={models}
          t={t}
          onUpdateSettings={handleUpdateSettings}
          onComplete={async () => {
            setShowOnboarding(false);
            await refreshData();
          }}
          onClose={() => setShowOnboarding(false)}
        />
      )}
    </div>
  );
};
