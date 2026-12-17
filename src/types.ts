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

export interface DiskMetric {
  mount: string;
  total_gb: number;
  used_gb: number;
  free_gb: number;
  usage_pct: number;
}

export interface GpuMetric {
  available: boolean;
  name: string;
  usage_pct: number;
  temp_c?: number | null;
  vram_used_mb?: number | null;
  vram_total_mb?: number | null;
}

export interface SystemMetrics {
  cpu_pct: number;
  mem_used_gb: number;
  mem_total_gb: number;
  mem_pct: number;
  gpu: GpuMetric;
  disks: DiskMetric[];
}
