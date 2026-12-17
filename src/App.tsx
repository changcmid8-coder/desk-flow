import React, { memo, startTransition, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { pinyin } from 'pinyin-pro';
import {
  AppWindow,
  Eye,
  EyeOff,
  Flame,
  Folder,
  FolderOpen,
  FolderPlus,
  Grid,
  Monitor,
  Pin,
  Plus,
  RefreshCw,
  Search,
  Shield,
  SlidersHorizontal,
  Terminal,
  X,
} from 'lucide-react';
import {
  AppEntry,
  FolderPortal,
  ItemStat,
  MonitorInfo,
  SubfolderHit,
  UserSettings,
} from './types';
import { FolderPortalCard } from './components/FolderPortalCard';
import { SysMonStrip } from './components/SysMonStrip';

type SearchResultItem =
  | { kind: 'app'; app: AppEntry }
  | { kind: 'folder'; name: string; path: string; sub: string };

const CATEGORY_TABS = ['全部', '高频', '已置顶', '系统', '常用', '开发', '游戏', '自定义'];

function matchWithPinyin(text: string, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  if (text.toLowerCase().includes(q)) return true;
  try {
    const pyFirst = pinyin(text, { pattern: 'first', toneType: 'none', separator: '' }).toLowerCase();
    if (pyFirst.includes(q)) return true;
    const pyFull = pinyin(text, { toneType: 'none', separator: '' }).toLowerCase();
    if (pyFull.includes(q)) return true;
  } catch {
    // fallback ignore
  }
  return false;
}

const ClockBlock: React.FC = memo(() => {
  const [now, setNow] = useState<Date>(() => new Date());
  useEffect(() => {
    const t = window.setInterval(() => setNow(new Date()), 10000);
    return () => window.clearInterval(t);
  }, []);
  const timeStr = now.toLocaleTimeString('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  });
  const dateStr = now.toLocaleDateString('zh-CN', {
    month: 'numeric',
    day: 'numeric',
    weekday: 'short',
  });
  return (
    <div className="clock-block">
      <span className="clock-time">{timeStr}</span>
      <span className="clock-date">{dateStr}</span>
    </div>
  );
});

const AppTile: React.FC<{
  app: AppEntry;
  onLaunch: (app: AppEntry) => void;
  onContext: (e: React.MouseEvent, app: AppEntry) => void;
}> = memo(({ app, onLaunch, onContext }) => (
  <button
    className="app-tile"
    onClick={() => onLaunch(app)}
    onContextMenu={(e) => onContext(e, app)}
    title={`${app.name}\n点击启动 · 右键置顶/管理员运行/隐藏`}
  >
    {app.pinned && (
      <span className="tile-pin-dot">
        <Pin size={11} fill="currentColor" />
      </span>
    )}
    {app.clicks > 0 && <span className="tile-heat-badge">{app.clicks}</span>}
    <div className="app-icon-box">
      {app.icon ? (
        <img src={app.icon} alt={app.name} decoding="async" />
      ) : (
        <AppWindow size={22} color="#38bdf8" />
      )}
    </div>
    <span className="app-tile-name">{app.name}</span>
  </button>
));

export const App: React.FC = () => {
  const [apps, setApps] = useState<AppEntry[]>([]);
  const [portals, setPortals] = useState<FolderPortal[]>([]);
  const [topFolders, setTopFolders] = useState<ItemStat[]>([]);
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [settings, setSettings] = useState<UserSettings>({
    monitor_index: 0,
    hide_desktop_icons: true,
    bg_opacity: 0.42,
    compact_mode: false,
    show_wallpaper: true,
    wallpaper_blur: 4,
  });
  const [wallpaperUrl, setWallpaperUrl] = useState<string | null>(null);

  const [activeTab, setActiveTab] = useState<string>('全部');
  const [query, setQuery] = useState<string>('');
  const [dirHits, setDirHits] = useState<SubfolderHit[]>([]);
  const [selectedIdx, setSelectedIdx] = useState<number>(0);
  const [scanning, setScanning] = useState<boolean>(false);
  const [showOpacityBar, setShowOpacityBar] = useState<boolean>(false);

  const [ctxMenu, setCtxMenu] = useState<{
    x: number;
    y: number;
    app: AppEntry;
  } | null>(null);

  const searchInputRef = useRef<HTMLInputElement | null>(null);

  // Close context menu on click outside
  useEffect(() => {
    const close = () => setCtxMenu(null);
    window.addEventListener('click', close);
    return () => window.removeEventListener('click', close);
  }, []);

  // Keyboard Ctrl+K / '/' focuses search
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey && e.key.toLowerCase() === 'k') || (e.key === '/' && document.activeElement !== searchInputRef.current)) {
        e.preventDefault();
        searchInputRef.current?.focus();
      } else if (e.key === 'Escape') {
        setQuery('');
        setCtxMenu(null);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const loadWallpaper = useCallback(async (blurPx: number) => {
    try {
      const wp = await invoke<string | null>('get_desktop_wallpaper', { blurPx });
      if (wp) setWallpaperUrl(wp);
    } catch {
      // ignore
    }
  }, []);

  const refreshApps = async (blurPxOverride?: number) => {
    setScanning(true);
    try {
      const [list] = await Promise.all([
        invoke<AppEntry[]>('scan_apps'),
        loadWallpaper(blurPxOverride ?? settings.wallpaper_blur),
      ]);
      setApps(list);
    } finally {
      setScanning(false);
    }
  };

  const refreshPortalsAndHot = async () => {
    const [p, hot] = await Promise.all([
      invoke<FolderPortal[]>('get_portals'),
      invoke<ItemStat[]>('get_top_folders'),
    ]);
    setPortals(p);
    setTopFolders(hot);
  };

  useEffect(() => {
    (async () => {
      const [m, s] = await Promise.all([
        invoke<MonitorInfo[]>('get_monitors'),
        invoke<UserSettings>('get_settings'),
      ]);
      setMonitors(m);
      setSettings(s);
      await Promise.all([refreshApps(s.wallpaper_blur), refreshPortalsAndHot()]);
    })();
  }, []);

  // Debounced subfolder search in Rust
  useEffect(() => {
    const q = query.trim();
    if (!q) {
      setDirHits([]);
      setSelectedIdx(0);
      return;
    }
    const timer = window.setTimeout(async () => {
      try {
        const hits = await invoke<SubfolderHit[]>('search_dirs', { query: q });
        setDirHits(hits);
      } catch {
        setDirHits([]);
      }
    }, 120);
    return () => window.clearTimeout(timer);
  }, [query]);

  const visibleApps = useMemo(() => {
    const base = apps.filter((a) => !a.hidden);
    if (activeTab === '全部') return base;
    if (activeTab === '高频') return base.filter((a) => a.clicks > 0);
    if (activeTab === '已置顶') return base.filter((a) => a.pinned);
    return base.filter((a) => a.category === activeTab);
  }, [apps, activeTab]);

  // Unified search dropdown results (apps + portals + deep subfolders)
  const searchResults = useMemo<SearchResultItem[]>(() => {
    const q = query.trim();
    if (!q) return [];
    const matchedApps: SearchResultItem[] = apps
      .filter((a) => !a.hidden && matchWithPinyin(a.name, q))
      .slice(0, 10)
      .map((app) => ({ kind: 'app', app }));

    const matchedPortals: SearchResultItem[] = portals
      .filter((p) => matchWithPinyin(p.label, q) || p.path.toLowerCase().includes(q.toLowerCase()))
      .map((p) => ({
        kind: 'folder',
        name: p.label,
        path: p.path,
        sub: '常用目录卡片',
      }));

    const seenPaths = new Set(
      matchedPortals.map((x) => (x.kind === 'folder' ? x.path.toLowerCase() : ''))
    );

    const matchedSubfolders: SearchResultItem[] = dirHits
      .filter((h) => !seenPaths.has(h.path.toLowerCase()))
      .map((h) => ({
        kind: 'folder',
        name: h.name,
        path: h.path,
        sub: `${h.parent_label} · ${h.path}`,
      }));

    return [...matchedApps, ...matchedPortals, ...matchedSubfolders].slice(0, 18);
  }, [query, apps, portals, dirHits]);

  const sortAppsByScore = (list: AppEntry[]) =>
    [...list].sort(
      (a, b) =>
        b.score - a.score ||
        a.name.toLowerCase().localeCompare(b.name.toLowerCase())
    );

  const handleLaunchApp = useCallback(async (app: AppEntry, asAdmin = false) => {
    try {
      const stat = await invoke<ItemStat>('launch_app_entry', {
        id: app.id,
        target: app.target,
        launchKind: app.launch_kind,
        asAdmin,
      });
      setQuery('');
      // In-place frecency update: zero full re-scan / zero wallpaper IPC churn
      setApps((prev) =>
        sortAppsByScore(
          prev.map((item) =>
            item.id === app.id
              ? {
                  ...item,
                  clicks: stat.clicks,
                  last_used: stat.last_used,
                  score: (item.pinned ? 1_000_000 : 0) + stat.clicks * 12 + 40,
                }
              : item
          )
        )
      );
    } catch (e) {
      console.error(e);
    }
  }, []);

  const handleTileContext = useCallback((e: React.MouseEvent, app: AppEntry) => {
    e.preventDefault();
    setCtxMenu({ x: e.clientX, y: e.clientY, app });
  }, []);

  const handleOpenFolder = async (path: string, inTerminal = false) => {
    if (inTerminal) {
      await invoke('open_terminal', { path });
    } else {
      await invoke('open_folder', { path, isDir: true });
    }
    setQuery('');
    await refreshPortalsAndHot();
  };

  const handleSearchKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (searchResults.length === 0) return;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setSelectedIdx((i) => (i + 1) % searchResults.length);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setSelectedIdx((i) => (i - 1 + searchResults.length) % searchResults.length);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const target = searchResults[selectedIdx] ?? searchResults[0];
      if (!target) return;
      if (target.kind === 'app') {
        handleLaunchApp(target.app, e.shiftKey);
      } else {
        handleOpenFolder(target.path, e.shiftKey);
      }
    }
  };

  const handleSwitchMonitor = async (idx: number) => {
    await invoke('attach_monitor', { monitorIndex: idx });
    setSettings((s) => ({ ...s, monitor_index: idx }));
  };

  const handleToggleNativeIcons = async () => {
    const nextHidden = !settings.hide_desktop_icons;
    await invoke('set_native_desktop_icons', { visible: !nextHidden });
    setSettings((s) => ({ ...s, hide_desktop_icons: nextHidden }));
  };

  const handleUpdateSetting = async (patch: Partial<UserSettings>) => {
    const next = { ...settings, ...patch };
    setSettings(next);
    await invoke('update_settings', { settings: next });
    if (patch.wallpaper_blur !== undefined) {
      await loadWallpaper(patch.wallpaper_blur);
    }
  };

  const handleAddPortal = async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: '选择要固定到桌面的文件夹',
    });
    if (typeof selected === 'string' && selected) {
      const label = selected.split(/[\\/]/).filter(Boolean).pop() ?? selected;
      await invoke('add_portal', { path: selected, label });
      await refreshPortalsAndHot();
    }
  };

  const handleAddCustomApp = async () => {
    const selected = await openDialog({
      directory: false,
      multiple: false,
      title: '选择要添加的应用 (.exe / .lnk)',
      filters: [{ name: '应用程序', extensions: ['exe', 'lnk', 'bat', 'cmd'] }],
    });
    if (typeof selected === 'string' && selected) {
      const file = selected.split(/[\\/]/).pop() ?? '应用';
      const name = file.replace(/\.[^.]+$/, '');
      await invoke('add_custom_app', { name, target: selected });
      await refreshApps();
    }
  };

  // Bezel-aware multi-monitor split calculation
  const spanLayout = useMemo(() => {
    if (settings.monitor_index !== 999 || monitors.length < 2) {
      return null;
    }
    const sortedByX = [...monitors].sort((a, b) => a.work_x - b.work_x);
    const minX = sortedByX[0].work_x;
    const maxR = Math.max(...sortedByX.map((m) => m.work_x + m.work_width));
    const totalW = Math.max(1, maxR - minX);
    const leftPct = (sortedByX[0].work_width / totalW) * 100;
    const rightPct = 100 - leftPct;
    return {
      leftPct: Math.max(25, Math.min(75, leftPct)),
      rightPct: Math.max(25, Math.min(75, rightPct)),
    };
  }, [settings.monitor_index, monitors]);

  const topBarNode = (
    <>
      <header className="top-bar">
        <ClockBlock />

        {/* Instant Search */}
        <div className="search-wrap">
          <div className="search-box">
            <Search size={16} color="#38bdf8" />
            <input
              ref={searchInputRef}
              className="search-input"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setSelectedIdx(0);
              }}
              onKeyDown={handleSearchKeyDown}
              placeholder="搜索应用、系统工具、目录（支持拼音首字母如 wx / hsz / dm）..."
            />
            {query ? (
              <button onClick={() => setQuery('')} title="清空">
                <X size={15} color="#94a3b8" />
              </button>
            ) : (
              <span className="search-kbd">Ctrl+K</span>
            )}
          </div>

          {query.trim() && (
            <div className="search-dropdown">
              {searchResults.length === 0 ? (
                <div style={{ padding: 14, fontSize: 13, color: '#94a3b8' }}>
                  没有匹配的应用或目录
                </div>
              ) : (
                searchResults.map((item, idx) => (
                  <button
                    key={item.kind === 'app' ? item.app.id : item.path}
                    className={`search-result-row ${idx === selectedIdx ? 'selected' : ''}`}
                    onClick={() =>
                      item.kind === 'app'
                        ? handleLaunchApp(item.app)
                        : handleOpenFolder(item.path)
                    }
                  >
                    {item.kind === 'app' ? (
                      <>
                        <div className="app-icon-box" style={{ width: 30, height: 30 }}>
                          {item.app.icon ? (
                            <img src={item.app.icon} alt="" style={{ width: 22, height: 22 }} />
                          ) : (
                            <AppWindow size={16} color="#38bdf8" />
                          )}
                        </div>
                        <div style={{ flex: 1, minWidth: 0 }}>
                          <div style={{ fontSize: 13.5, fontWeight: 600 }}>
                            {item.app.name}
                          </div>
                          <div style={{ fontSize: 11, color: '#94a3b8' }}>
                            {item.app.category} · 使用 {item.app.clicks} 次
                          </div>
                        </div>
                        <span className="search-kbd">应用</span>
                      </>
                    ) : (
                      <>
                        <div className="app-icon-box" style={{ width: 30, height: 30 }}>
                          <Folder size={17} color="#fbbf24" />
                        </div>
                        <div style={{ flex: 1, minWidth: 0 }}>
                          <div style={{ fontSize: 13.5, fontWeight: 600 }}>
                            {item.name}
                          </div>
                          <div
                            style={{
                              fontSize: 11,
                              color: '#94a3b8',
                              whiteSpace: 'nowrap',
                              overflow: 'hidden',
                              textOverflow: 'ellipsis',
                            }}
                          >
                            {item.sub}
                          </div>
                        </div>
                        <span className="search-kbd">目录</span>
                      </>
                    )}
                  </button>
                ))
              )}
            </div>
          )}
        </div>

        {/* Multi-monitor & Desktop Controls */}
        <div className="top-actions">
          {monitors.length > 0 && (
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
              <Monitor size={14} color="#38bdf8" />
              <select
                className="monitor-select"
                value={settings.monitor_index}
                onChange={(e) => handleSwitchMonitor(Number(e.target.value))}
                title="选择 DeskFlow 覆盖的显示器"
              >
                {monitors.map((m) => (
                  <option key={m.index} value={m.index}>
                    {m.name}
                  </option>
                ))}
                {monitors.length > 1 && (
                  <option value={999}>跨全部显示器 ({monitors.length} 屏)</option>
                )}
              </select>
            </div>
          )}

          <button
            className={`pill-btn ${settings.hide_desktop_icons ? 'active' : ''}`}
            onClick={handleToggleNativeIcons}
            title="一键隐藏或恢复 Windows 原生桌面图标"
          >
            {settings.hide_desktop_icons ? <EyeOff size={13} /> : <Eye size={13} />}
            {settings.hide_desktop_icons ? '原图标已隐藏' : '原图标已显示'}
          </button>

          <button
            className={`pill-btn ${showOpacityBar ? 'active' : ''}`}
            onClick={() => setShowOpacityBar((v) => !v)}
            title="调整壁纸融合、模糊度与网格密度"
          >
            <SlidersHorizontal size={13} />
          </button>

          <button
            className="pill-btn"
            onClick={() => refreshApps()}
            title="重新扫描全部应用与实时壁纸"
          >
            <RefreshCw size={13} className={scanning ? 'spin' : ''} />
          </button>
        </div>
      </header>

      <SysMonStrip onOpenDrive={(p) => handleOpenFolder(p)} />

      {showOpacityBar && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'flex-end',
            gap: 14,
            flexWrap: 'wrap',
            padding: '8px 14px',
            borderRadius: 12,
            background: 'rgba(12, 18, 32, 0.86)',
            backdropFilter: 'blur(16px)',
            border: '1px solid rgba(255,255,255,0.14)',
            fontSize: 12,
          }}
        >
          <button
            className={`pill-btn ${settings.show_wallpaper ? 'active' : ''}`}
            onClick={() =>
              handleUpdateSetting({ show_wallpaper: !settings.show_wallpaper })
            }
          >
            {settings.show_wallpaper ? '壁纸融合：开' : '壁纸融合：关'}
          </button>

          {settings.show_wallpaper && (
            <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <span>壁纸模糊: {settings.wallpaper_blur}px</span>
              <input
                type="range"
                min={0}
                max={18}
                step={1}
                value={settings.wallpaper_blur}
                onChange={(e) =>
                  handleUpdateSetting({ wallpaper_blur: Number(e.target.value) })
                }
              />
            </label>
          )}

          <label style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <span>暗色遮罩: {Math.round(settings.bg_opacity * 100)}%</span>
            <input
              type="range"
              min={0.08}
              max={0.85}
              step={0.04}
              value={settings.bg_opacity}
              onChange={(e) =>
                handleUpdateSetting({ bg_opacity: Number(e.target.value) })
              }
            />
          </label>

          <button
            className={`pill-btn ${settings.compact_mode ? 'active' : ''}`}
            onClick={() =>
              handleUpdateSetting({ compact_mode: !settings.compact_mode })
            }
          >
            <Grid size={13} />
            {settings.compact_mode ? '紧凑网格' : '舒适网格'}
          </button>
        </div>
      )}
    </>
  );

  const appsPaneNode = (
    <section className="pane-panel">
      <div className="pane-header">
        <div className="pane-title">
          <Flame size={16} color="#38bdf8" />
          <span>智能应用启动台</span>
          <span style={{ fontSize: 11.5, color: '#94a3b8', fontWeight: 500 }}>
            ({visibleApps.length} · 按使用频率自动排序)
          </span>
        </div>

        <button className="pill-btn" onClick={handleAddCustomApp}>
          <Plus size={13} />
          添加应用
        </button>
      </div>

      <div className="filter-tabs">
        {CATEGORY_TABS.map((tab) => (
          <button
            key={tab}
            className={`filter-tab ${activeTab === tab ? 'active' : ''}`}
            onClick={() => startTransition(() => setActiveTab(tab))}
          >
            {tab}
          </button>
        ))}
      </div>

      <div className={`app-grid ${settings.compact_mode ? 'compact' : ''}`}>
        {visibleApps.map((app) => (
          <AppTile
            key={app.id}
            app={app}
            onLaunch={handleLaunchApp}
            onContext={handleTileContext}
          />
        ))}
      </div>
    </section>
  );

  const foldersPaneNode = (
    <section className="pane-panel">
      <div className="pane-header">
        <div className="pane-title">
          <FolderOpen size={16} color="#fbbf24" />
          <span>文件夹直达看板</span>
        </div>

        <button className="pill-btn active" onClick={handleAddPortal}>
          <FolderPlus size={13} />
          添加目录卡片
        </button>
      </div>

      {topFolders.length > 0 && (
        <div className="top-folders-bar">
          <span style={{ fontSize: 11.5, color: '#94a3b8' }}>高频直达:</span>
          {topFolders.slice(0, 6).map((f) => {
            const shortName =
              f.id.split(/[\\/]/).filter(Boolean).pop() ?? f.id;
            return (
              <button
                key={f.id}
                className="hot-folder-chip"
                onClick={() => handleOpenFolder(f.id)}
                title={`${f.id}（已访问 ${f.clicks} 次）`}
              >
                <Folder size={12} />
                <span
                  style={{
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {shortName}
                </span>
                <span style={{ opacity: 0.7 }}>{f.clicks}</span>
              </button>
            );
          })}
        </div>
      )}

      <div className="portals-list">
        {portals.map((portal) => (
          <FolderPortalCard
            key={portal.id}
            portal={portal}
            onRemove={async (id) => {
              await invoke('remove_portal', { id });
              await refreshPortalsAndHot();
            }}
            onFolderOpened={refreshPortalsAndHot}
          />
        ))}
      </div>
    </section>
  );

  return (
    <div
      className="desk-shell"
      style={spanLayout ? { padding: '16px 4px' } : undefined}
    >
      {/* Real Windows Wallpaper Fusion Layer (pre-blurred once in Rust -> zero CPU blur repaint lag!) */}
      {settings.show_wallpaper && wallpaperUrl && (
        <div
          className="wallpaper-layer"
          style={{
            backgroundImage: `url("${wallpaperUrl}")`,
          }}
        />
      )}
      <div
        className="wallpaper-scrim"
        style={{
          background: `rgba(7, 11, 20, ${settings.bg_opacity})`,
        }}
      />

      {/* Bezel-Aware Multi-Monitor Layout vs Single-Monitor Dual-Pane Layout */}
      {spanLayout ? (
        <div
          className="span-two-screens"
          style={{
            gridTemplateColumns: `${spanLayout.leftPct}% ${spanLayout.rightPct}%`,
          }}
        >
          <div className="span-screen-col">
            {topBarNode}
            {appsPaneNode}
          </div>
          <div className="span-screen-col">{foldersPaneNode}</div>
        </div>
      ) : (
        <div className="desk-content-layer">
          {topBarNode}
          <main className="dual-grid">
            {appsPaneNode}
            {foldersPaneNode}
          </main>
        </div>
      )}

      {/* App Tile Right-Click Context Menu */}
      {ctxMenu && (
        <div
          className="ctx-menu"
          style={{
            left: Math.min(ctxMenu.x, window.innerWidth - 190),
            top: Math.min(ctxMenu.y, window.innerHeight - 170),
          }}
          onClick={(e) => e.stopPropagation()}
        >
          <button
            className="ctx-item"
            onClick={async () => {
              const targetApp = ctxMenu.app;
              const nextPinned = await invoke<boolean>('toggle_pin_item', {
                id: targetApp.id,
                kind: 'app',
              });
              setCtxMenu(null);
              setApps((prev) =>
                sortAppsByScore(
                  prev.map((item) =>
                    item.id === targetApp.id
                      ? {
                          ...item,
                          pinned: nextPinned,
                          score:
                            (nextPinned ? 1_000_000 : 0) +
                            item.clicks * 12 +
                            (item.last_used > 0 ? 40 : 0),
                        }
                      : item
                  )
                )
              );
            }}
          >
            <Pin size={14} color="#fbbf24" />
            {ctxMenu.app.pinned ? '取消置顶' : '置顶到最前'}
          </button>

          {ctxMenu.app.launch_kind !== 'uwp' &&
            !ctxMenu.app.target.startsWith('shell:') &&
            !ctxMenu.app.target.startsWith('ms-settings:') && (
              <>
                <button
                  className="ctx-item"
                  onClick={() => {
                    const a = ctxMenu.app;
                    setCtxMenu(null);
                    handleLaunchApp(a, true);
                  }}
                >
                  <Shield size={14} color="#38bdf8" />
                  以管理员身份运行
                </button>
                <button
                  className="ctx-item"
                  onClick={async () => {
                    const target = ctxMenu.app.target;
                    setCtxMenu(null);
                    await invoke('reveal_item', { path: target });
                  }}
                >
                  <Terminal size={14} color="#94a3b8" />
                  打开所在位置
                </button>
              </>
            )}

          <button
            className="ctx-item danger"
            onClick={async () => {
              const targetId = ctxMenu.app.id;
              await invoke('hide_app_entry', {
                id: targetId,
                hidden: true,
              });
              setCtxMenu(null);
              setApps((prev) =>
                prev.map((item) =>
                  item.id === targetId ? { ...item, hidden: true } : item
                )
              );
            }}
          >
            <EyeOff size={14} />
            从桌面墙隐藏
          </button>
        </div>
      )}
    </div>
  );
};

export default App;
