import React, { useEffect, useState } from 'react';
import { Activity, Download, RefreshCw } from 'lucide-react';
import type { TranslationDict } from '../i18n';
import { echoApi } from '../lib/tauri';
import type { DiagnosticsSnapshot } from '../types/echo';

interface DiagnosticsViewProps {
  t: TranslationDict;
}

export const DiagnosticsView: React.FC<DiagnosticsViewProps> = ({ t }) => {
  const [diag, setDiag] = useState<DiagnosticsSnapshot | null>(null);
  const [testResult, setTestResult] = useState<string | null>(null);

  const load = async () => {
    const snap = await echoApi.getDiagnostics();
    setDiag(snap);
  };

  useEffect(() => {
    load().catch(() => undefined);
  }, []);

  const handleRunTest = async () => {
    const res = await echoApi.runConnectionTest();
    setTestResult(`${res.ok ? 'OK' : 'FAIL'} (${res.latency_ms} ms): ${res.message}`);
    await load();
  };

  const handleExport = async () => {
    const json = await echoApi.exportDiagnostics();
    const blob = new Blob([json], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `echo-diagnostics-${Date.now()}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-bold">{t.diagnostics.title}</h1>
        <div className="flex gap-2">
          <button
            onClick={handleRunTest}
            className="px-3 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-medium flex items-center gap-1.5"
          >
            <RefreshCw className="w-3.5 h-3.5" />
            {t.diagnostics.runTest}
          </button>
          <button
            onClick={handleExport}
            className="px-3 py-2 rounded-lg echo-surface-elevated border text-xs font-medium flex items-center gap-1.5"
          >
            <Download className="w-3.5 h-3.5" />
            {t.diagnostics.exportJson}
          </button>
        </div>
      </div>

      {testResult && (
        <div className="p-3 rounded-xl echo-surface-elevated border border-indigo-500/40 text-sm">
          {testResult}
        </div>
      )}

      {diag && (
        <>
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-3">
            {diag.components.map((c) => (
              <div key={c.name} className="echo-surface border rounded-xl p-4 space-y-1">
                <div className="flex items-center justify-between">
                  <span className="text-sm font-medium">{c.name}</span>
                  <span
                    className={`text-[11px] px-2 py-0.5 rounded uppercase ${
                      c.status === 'ok'
                        ? 'bg-emerald-500/20 text-emerald-300'
                        : c.status === 'degraded'
                          ? 'bg-amber-500/20 text-amber-300'
                          : c.status === 'error'
                            ? 'bg-rose-500/20 text-rose-300'
                            : 'bg-slate-500/20 text-slate-300'
                    }`}
                  >
                    {c.status}
                  </span>
                </div>
                <div className="text-xs echo-text-muted">{c.detail}</div>
              </div>
            ))}
          </div>

          <div className="echo-surface border rounded-xl p-4 grid grid-cols-2 md:grid-cols-4 gap-4">
            <div>
              <div className="text-xs echo-text-muted">{t.diagnostics.captureLatency}</div>
              <div className="font-semibold">
                {diag.capture_latency_ms !== null ? `${diag.capture_latency_ms.toFixed(1)} ms` : '—'}
              </div>
            </div>
            <div>
              <div className="text-xs echo-text-muted">{t.diagnostics.wsRtt}</div>
              <div className="font-semibold">
                {diag.ws_rtt_ms !== null ? `${diag.ws_rtt_ms.toFixed(1)} ms` : '—'}
              </div>
            </div>
            <div>
              <div className="text-xs echo-text-muted">{t.diagnostics.firstToken}</div>
              <div className="font-semibold">
                {diag.first_token_ms !== null ? `${diag.first_token_ms.toFixed(1)} ms` : '—'}
              </div>
            </div>
            <div>
              <div className="text-xs echo-text-muted">{t.diagnostics.droppedFrames}</div>
              <div className="font-semibold">{diag.dropped_audio_frames}</div>
            </div>
          </div>

          <div className="echo-surface border rounded-xl p-4 space-y-2">
            <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider echo-text-muted">
              <Activity className="w-3.5 h-3.5" />
              {t.diagnostics.errorLog}
            </div>
            {diag.logs.length === 0 ? (
              <div className="text-sm echo-text-muted py-4">{t.common.noData}</div>
            ) : (
              <div className="space-y-1.5 max-h-60 overflow-y-auto font-mono text-xs">
                {diag.logs.map((entry, idx) => (
                  <div key={idx} className="p-2 rounded echo-surface-elevated">
                    [{entry.level}] [{entry.component}] {entry.message}
                  </div>
                ))}
              </div>
            )}
          </div>
        </>
      )}
    </div>
  );
};
