import React, { useEffect, useState } from 'react';
import { Download, Search, Trash2 } from 'lucide-react';
import type { TranslationDict } from '../i18n';
import { echoApi } from '../lib/tauri';
import type { AppMode, ConversationTurn, SessionRecord } from '../types/echo';
import { MarkdownRenderer } from '../components/MarkdownRenderer';

interface HistoryViewProps {
  sessions: SessionRecord[];
  t: TranslationDict;
  onRefresh: () => void;
}

export const HistoryView: React.FC<HistoryViewProps> = ({ sessions, t, onRefresh }) => {
  const [search, setSearch] = useState('');
  const [modeFilter, setModeFilter] = useState<'all' | AppMode>('all');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [turns, setTurns] = useState<ConversationTurn[]>([]);

  useEffect(() => {
    if (!selectedId) {
      setTurns([]);
      return;
    }
    echoApi.getSessionTurns(selectedId).then(setTurns).catch(() => setTurns([]));
  }, [selectedId]);

  const filtered = sessions.filter((s) => {
    const matchesMode = modeFilter === 'all' || s.mode === modeFilter;
    const matchesSearch =
      !search.trim() ||
      s.title.toLowerCase().includes(search.toLowerCase()) ||
      s.model_id.toLowerCase().includes(search.toLowerCase());
    return matchesMode && matchesSearch;
  });

  const selectedSession = sessions.find((s) => s.id === selectedId) ?? null;

  const downloadFile = (filename: string, content: string, mime: string) => {
    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = filename;
    a.click();
    URL.revokeObjectURL(url);
  };

  const handleExportMd = async () => {
    if (!selectedId) return;
    const md = await echoApi.exportSessionMarkdown(selectedId);
    downloadFile(`echo-session-${selectedId}.md`, md, 'text/markdown');
  };

  const handleExportJson = () => {
    if (!selectedSession) return;
    downloadFile(
      `echo-session-${selectedSession.id}.json`,
      JSON.stringify({ session: selectedSession, turns }, null, 2),
      'application/json'
    );
  };

  const handleDelete = async (id: string) => {
    await echoApi.deleteSession(id);
    if (selectedId === id) setSelectedId(null);
    onRefresh();
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-2xl font-bold">{t.history.title}</h1>
        <div className="flex items-center gap-2">
          <div className="relative">
            <Search className="w-4 h-4 absolute left-3 top-2.5 echo-text-muted" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t.common.search}
              className="pl-9 pr-3 py-2 rounded-lg echo-surface border text-sm"
            />
          </div>
          <select
            value={modeFilter}
            onChange={(e) => setModeFilter(e.target.value as 'all' | AppMode)}
            className="px-3 py-2 rounded-lg echo-surface border text-sm"
          >
            <option value="all">{t.history.allModes}</option>
            {(Object.keys(t.modes) as AppMode[]).map((m) => (
              <option key={m} value={m}>
                {t.modes[m]}
              </option>
            ))}
          </select>
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        <div className="echo-surface border rounded-xl p-3 space-y-2 max-h-[540px] overflow-y-auto">
          {filtered.length === 0 ? (
            <div className="text-sm echo-text-muted p-6 text-center">{t.common.noData}</div>
          ) : (
            filtered.map((s) => (
              <div
                key={s.id}
                onClick={() => setSelectedId(s.id)}
                className={`p-3 rounded-lg border cursor-pointer transition flex items-start justify-between gap-2 ${
                  selectedId === s.id
                    ? 'border-indigo-500 bg-indigo-500/15'
                    : 'echo-surface-elevated hover:border-indigo-500/40'
                }`}
              >
                <div className="min-w-0">
                  <div className="text-sm font-medium truncate">{s.title}</div>
                  <div className="text-xs echo-text-muted">
                    {t.modes[s.mode]} · {s.model_id}
                  </div>
                </div>
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    handleDelete(s.id);
                  }}
                  className="p-1 rounded hover:bg-rose-500/20 text-rose-400"
                  title={t.common.delete}
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
            ))
          )}
        </div>

        <div className="lg:col-span-2 echo-surface border rounded-xl p-4 space-y-4 min-h-[360px]">
          {!selectedSession ? (
            <div className="text-sm echo-text-muted py-12 text-center">{t.history.selectPrompt}</div>
          ) : (
            <>
              <div className="flex flex-wrap items-center justify-between gap-2 pb-3 border-b border-[var(--border-subtle)]">
                <div>
                  <h2 className="font-semibold">{selectedSession.title}</h2>
                  <div className="text-xs echo-text-muted">
                    {t.modes[selectedSession.mode]} · {selectedSession.model_id} · {selectedSession.total_tokens} tok
                  </div>
                </div>
                <div className="flex gap-2">
                  <button
                    onClick={handleExportMd}
                    className="px-3 py-1.5 rounded-lg echo-surface-elevated border text-xs flex items-center gap-1.5"
                  >
                    <Download className="w-3.5 h-3.5" />
                    {t.history.exportMd}
                  </button>
                  <button
                    onClick={handleExportJson}
                    className="px-3 py-1.5 rounded-lg echo-surface-elevated border text-xs flex items-center gap-1.5"
                  >
                    <Download className="w-3.5 h-3.5" />
                    {t.history.exportJson}
                  </button>
                </div>
              </div>

              <div className="space-y-3 max-h-[440px] overflow-y-auto pr-1">
                {turns.length === 0 ? (
                  <div className="text-sm echo-text-muted">{t.common.noData}</div>
                ) : (
                  turns.map((turn) => (
                    <div key={turn.id} className="p-3 rounded-lg echo-surface-elevated border space-y-1">
                      <div className="text-xs font-semibold uppercase echo-text-muted">{turn.role}</div>
                      {turn.detected_question && (
                        <div className="text-xs text-indigo-400">{turn.detected_question}</div>
                      )}
                      <MarkdownRenderer content={turn.content} />
                    </div>
                  ))
                )}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
};
