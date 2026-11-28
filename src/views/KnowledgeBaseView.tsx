import React, { useEffect, useState } from 'react';
import { CheckCircle2, FileText, FolderPlus, Trash2, Upload } from 'lucide-react';
import type { TranslationDict } from '../i18n';
import { echoApi } from '../lib/tauri';
import type { AppSettings, Workspace, WorkspaceDocument } from '../types/echo';

interface KnowledgeBaseViewProps {
  settings: AppSettings;
  t: TranslationDict;
  onUpdateSettings: (next: AppSettings) => Promise<void>;
}

export const KnowledgeBaseView: React.FC<KnowledgeBaseViewProps> = ({
  settings,
  t,
  onUpdateSettings,
}) => {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(settings.active_workspace_id);
  const [documents, setDocuments] = useState<WorkspaceDocument[]>([]);
  const [newName, setNewName] = useState('');
  const [newDesc, setNewDesc] = useState('');
  const [uploadError, setUploadError] = useState<string | null>(null);

  const loadWorkspaces = async () => {
    const list = await echoApi.listWorkspaces();
    setWorkspaces(list);
    if (!selectedId && list.length > 0) {
      setSelectedId(list[0].id);
    }
  };

  const loadDocs = async (wsId: string) => {
    const docs = await echoApi.listDocuments(wsId);
    setDocuments(docs);
  };

  useEffect(() => {
    loadWorkspaces().catch(() => undefined);
  }, []);

  useEffect(() => {
    if (selectedId) {
      loadDocs(selectedId).catch(() => setDocuments([]));
    } else {
      setDocuments([]);
    }
  }, [selectedId]);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newName.trim()) return;
    const created = await echoApi.createWorkspace(newName.trim(), newDesc.trim() || undefined);
    setNewName('');
    setNewDesc('');
    setSelectedId(created.id);
    await loadWorkspaces();
  };

  const handleDeleteWorkspace = async (id: string) => {
    await echoApi.deleteWorkspace(id);
    if (selectedId === id) setSelectedId(null);
    if (settings.active_workspace_id === id) {
      await onUpdateSettings({ ...settings, active_workspace_id: null });
    }
    await loadWorkspaces();
  };

  const handleUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file || !selectedId) return;
    setUploadError(null);
    const MAX_UPLOAD_BYTES = 16 * 1024 * 1024;
    if (file.size > MAX_UPLOAD_BYTES) {
      setUploadError(`"${file.name}" exceeds the 16 MiB maximum file size.`);
      e.target.value = '';
      return;
    }
    try {
      const buffer = await file.arrayBuffer();
      const bytes = Array.from(new Uint8Array(buffer));
      await echoApi.uploadDocument({
        workspaceId: selectedId,
        filename: file.name,
        mimeType: file.type || 'application/octet-stream',
        bytes,
      });
      await loadDocs(selectedId);
    } catch (err) {
      setUploadError(err instanceof Error ? err.message : String(err));
    } finally {
      e.target.value = '';
    }
  };

  const handleDeleteDoc = async (docId: string) => {
    await echoApi.deleteDocument(docId);
    if (selectedId) await loadDocs(selectedId);
  };

  return (
    <div className="space-y-6">
      <h1 className="text-2xl font-bold">{t.knowledge.title}</h1>

      <form onSubmit={handleCreate} className="echo-surface border rounded-xl p-4 flex flex-wrap gap-3">
        <input
          type="text"
          value={newName}
          onChange={(e) => setNewName(e.target.value)}
          placeholder={t.knowledge.workspaceName}
          className="flex-1 min-w-[180px] px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
        />
        <input
          type="text"
          value={newDesc}
          onChange={(e) => setNewDesc(e.target.value)}
          placeholder={t.knowledge.workspaceDesc}
          className="flex-1 min-w-[200px] px-3 py-2 rounded-lg echo-surface-elevated border text-sm"
        />
        <button
          type="submit"
          disabled={!newName.trim()}
          className="px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-white text-sm font-medium flex items-center gap-1.5"
        >
          <FolderPlus className="w-4 h-4" />
          {t.knowledge.create}
        </button>
      </form>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        <div className="echo-surface border rounded-xl p-4 space-y-2">
          <h2 className="text-xs font-semibold uppercase tracking-wider echo-text-muted mb-2">
            {t.knowledge.workspaces}
          </h2>
          {workspaces.length === 0 ? (
            <div className="text-sm echo-text-muted">{t.knowledge.noWorkspaces}</div>
          ) : (
            workspaces.map((ws) => {
              const isActive = settings.active_workspace_id === ws.id;
              return (
                <div
                  key={ws.id}
                  onClick={() => setSelectedId(ws.id)}
                  className={`p-3 rounded-lg border cursor-pointer space-y-2 ${
                    selectedId === ws.id
                      ? 'border-indigo-500 bg-indigo-500/15'
                      : 'echo-surface-elevated'
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="text-sm font-medium">{ws.name}</div>
                      {ws.description && <div className="text-xs echo-text-muted">{ws.description}</div>}
                    </div>
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        handleDeleteWorkspace(ws.id);
                      }}
                      className="p-1 text-rose-400 hover:bg-rose-500/20 rounded"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                  <button
                    onClick={(e) => {
                      e.stopPropagation();
                      onUpdateSettings({ ...settings, active_workspace_id: ws.id });
                    }}
                    className={`text-xs px-2.5 py-1 rounded-md flex items-center gap-1 ${
                      isActive
                        ? 'bg-emerald-500/20 text-emerald-300'
                        : 'bg-white/10 hover:bg-white/15 echo-text-muted'
                    }`}
                  >
                    <CheckCircle2 className="w-3 h-3" />
                    {isActive ? t.knowledge.active : t.knowledge.setActive}
                  </button>
                </div>
              );
            })
          )}
        </div>

        <div className="lg:col-span-2 echo-surface border rounded-xl p-4 space-y-4">
          <div className="flex items-center justify-between">
            <h2 className="font-semibold">{t.knowledge.documents}</h2>
            {selectedId && (
              <label className="px-3 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-medium flex items-center gap-1.5 cursor-pointer">
                <Upload className="w-3.5 h-3.5" />
                {t.knowledge.uploadFile}
                <input type="file" className="hidden" onChange={handleUpload} />
              </label>
            )}
          </div>

          {uploadError && (
            <div className="px-3 py-2 rounded-lg bg-rose-500/15 border border-rose-500/30 text-xs text-rose-300">
              {uploadError}
            </div>
          )}

          {documents.length === 0 ? (
            <div className="text-sm echo-text-muted py-10 text-center">{t.knowledge.noDocs}</div>
          ) : (
            <div className="space-y-2">
              {documents.map((doc) => (
                <div
                  key={doc.id}
                  className="p-3 rounded-lg echo-surface-elevated border flex items-center justify-between gap-3"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <FileText className="w-4 h-4 text-indigo-400 shrink-0" />
                    <div className="min-w-0">
                      <div className="text-sm font-medium truncate">{doc.filename}</div>
                      <div className="text-xs echo-text-muted">
                        {doc.mime_type} · {(doc.size_bytes / 1024).toFixed(1)} KB · {t.knowledge.fileStatus}:{' '}
                        {doc.status}
                      </div>
                    </div>
                  </div>
                  <button
                    onClick={() => handleDeleteDoc(doc.id)}
                    className="p-1.5 text-rose-400 hover:bg-rose-500/20 rounded"
                  >
                    <Trash2 className="w-4 h-4" />
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
