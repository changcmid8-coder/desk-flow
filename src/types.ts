export interface MonitorInfo {
  index: number;
  name: string;
  is_primary: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
  work_x: number;
  work_y: number;
  work_width: number;
  work_height: number;
}

export interface AppEntry {
  id: string;
  name: string;
  target: string;
  launch_kind: 'system' | 'shortcut' | 'uwp' | 'custom' | string;
  category: string;
  icon?: string | null;
  clicks: number;
  last_used: number;
  pinned: boolean;
  hidden: boolean;
  score: number;
}

export interface FolderPortal {
  id: string;
  path: string;
  label: string;
  sort_order: number;
}

export interface FsEntry {
  name: string;
  path: string;
  is_dir: boolean;
  modified: number;
  ext: string;
}

export interface SubfolderHit {
  name: string;
  path: string;
  parent_label: string;
}

export interface ItemStat {
  id: string;
  kind: string;
  clicks: number;
  last_used: number;
  pinned: boolean;
  hidden: boolean;
  category: string;
}

export interface UserSettings {
  monitor_index: number;
  hide_desktop_icons: boolean;
  bg_opacity: number;
  compact_mode: boolean;
  show_wallpaper: boolean;
  wallpaper_blur: number;
}
