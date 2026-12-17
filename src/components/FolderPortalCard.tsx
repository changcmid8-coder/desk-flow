import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  ArrowLeft,
  ChevronRight,
  Code2,
  ExternalLink,
  FileText,
  Folder,
  RefreshCw,
  Terminal,
  Trash2,
} from 'lucide-react';
import { FolderPortal, FsEntry } from '../types';

interface FolderPortalCardProps {
  portal: FolderPortal;
  onRemove: (id: string) => void;
  onFolderOpened: () => void;
}

export const FolderPortalCard: React.FC<FolderPortalCardProps> = ({
  portal,
  onRemove,
  onFolderOpened,
}) => {
  const [currentPath, setCurrentPath] = useState<string>(portal.path);
  const [entries, setEntries] = useState<FsEntry[]>([]);
  const [error, setError] = useState<string | null>(null);

  const loadEntries = async (targetPath: string) => {
    try {
      const list = await invoke<FsEntry[]>('list_dir', {
        path: targetPath,
        maxItems: 45,
      });
      setEntries(list);
      setError(null);
    } catch (e) {
      setError(String(e));
      setEntries([]);
    }
  };

  useEffect(() => {
    setCurrentPath(portal.path);
  }, [portal.path]);

  useEffect(() => {
    loadEntries(currentPath);
  }, [currentPath]);

  const isAtRoot = currentPath.toLowerCase() === portal.path.toLowerCase();

  const goParent = () => {
    if (isAtRoot) return;
    const norm = currentPath.replace(/[\\/]+$/, '');
    const idx = Math.max(norm.lastIndexOf('\\'), norm.lastIndexOf('/'));
    if (idx > 0) {
      const parent = norm.slice(0, idx);
      setCurrentPath(parent.length >= portal.path.length ? parent : portal.path);
    } else {
      setCurrentPath(portal.path);
    }
  };

  const openPath = async (path: string, isDir: boolean) => {
    await invoke('open_folder', { path, isDir });
    if (isDir) onFolderOpened();
  };

  const displayTitle = isAtRoot
    ? portal.label
    : `${portal.label} / ${currentPath.split(/[\\/]/).filter(Boolean).pop()}`;

  return (
    <div className="portal-card">
      <div className="portal-card-head">
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, minWidth: 0 }}>
          {!isAtRoot && (
            <button className="icon-mini-btn" onClick={goParent} title="返回上一级">
              <ArrowLeft size={13} />
            </button>
          )}
          <button
            className="portal-title-btn"
            onClick={() => openPath(currentPath, true)}
            title={`点击在资源管理器打开：${currentPath}`}
          >
            <Folder size={14} color="#fbbf24" style={{ flexShrink: 0 }} />
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>
              {displayTitle}
            </span>
          </button>
        </div>

        <div className="portal-head-actions">
          <button
            className="icon-mini-btn"
            onClick={() => invoke('open_terminal', { path: currentPath }).then(onFolderOpened)}
            title="在此目录打开终端"
          >
            <Terminal size={13} />
          </button>
          <button
            className="icon-mini-btn"
            onClick={() => invoke('open_vscode', { path: currentPath }).then(onFolderOpened)}
            title="用 VS Code 打开"
          >
            <Code2 size={13} />
          </button>
          <button
            className="icon-mini-btn"
            onClick={() => loadEntries(currentPath)}
            title="刷新目录"
          >
            <RefreshCw size={12} />
          </button>
          <button
            className="icon-mini-btn"
            onClick={() => onRemove(portal.id)}
            title="移除此目录卡片"
          >
            <Trash2 size={12} />
          </button>
        </div>
      </div>

      <div className="portal-entries">
        {error ? (
          <div style={{ padding: 12, fontSize: 12, color: '#f87171' }}>{error}</div>
        ) : entries.length === 0 ? (
          <div style={{ padding: 12, fontSize: 12, color: '#64748b' }}>
            空文件夹
          </div>
        ) : (
          entries.map((item) => (
            <div key={item.path} className="fs-row">
              <button
                className="fs-row-main"
                onClick={() => openPath(item.path, item.is_dir)}
                title={item.path}
              >
                {item.is_dir ? (
                  <Folder size={14} color="#fbbf24" style={{ flexShrink: 0 }} />
                ) : (
                  <FileText size={13} color="#94a3b8" style={{ flexShrink: 0 }} />
                )}
                <span className="fs-row-name">{item.name}</span>
              </button>

              {item.is_dir ? (
                <button
                  className="icon-mini-btn"
                  onClick={() => setCurrentPath(item.path)}
                  title="在卡片内展开子目录"
                >
                  <ChevronRight size={13} />
                </button>
              ) : (
                <button
                  className="icon-mini-btn"
                  onClick={() => openPath(item.path, false)}
                  title="打开文件"
                >
                  <ExternalLink size={12} />
                </button>
              )}
            </div>
          ))
        )}
      </div>
    </div>
  );
};
