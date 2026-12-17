use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{Disks, System};

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskMetric {
    pub mount: String,
    pub total_gb: f64,
    pub used_gb: f64,
    pub free_gb: f64,
    pub usage_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuMetric {
    pub available: bool,
    pub name: String,
    pub usage_pct: f32,
    pub temp_c: Option<f32>,
    pub vram_used_mb: Option<f32>,
    pub vram_total_mb: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemMetrics {
    pub cpu_pct: f32,
    pub mem_used_gb: f64,
    pub mem_total_gb: f64,
    pub mem_pct: f32,
    pub gpu: GpuMetric,
    pub disks: Vec<DiskMetric>,
}

pub struct SysMonState {
    sys: Mutex<System>,
    disks: Mutex<(Option<Instant>, Disks, Vec<DiskMetric>)>,
    gpu_cache: Arc<Mutex<GpuMetric>>,
}

impl SysMonState {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        let disks = Disks::new_with_refreshed_list();
        let initial_disks = collect_disks(&disks);

        let gpu_cache = Arc::new(Mutex::new(GpuMetric {
            available: false,
            name: "GPU".to_string(),
            usage_pct: 0.0,
            temp_c: None,
            vram_used_mb: None,
            vram_total_mb: None,
        }));

        // Dedicated low-priority background thread for GPU polling so IPC never blocks!
        let gpu_clone = gpu_cache.clone();
        std::thread::spawn(move || {
            let has_nvidia = has_nvidia_smi();
            let interval = if has_nvidia {
                Duration::from_secs(3)
            } else {
                Duration::from_secs(8)
            };
            loop {
                let m = if has_nvidia {
                    query_nvidia_smi()
                } else {
                    query_windows_gpu_counter()
                };
                if let Ok(mut g) = gpu_clone.lock() {
                    *g = m;
                }
                std::thread::sleep(interval);
            }
        });

        Self {
            sys: Mutex::new(sys),
            disks: Mutex::new((Some(Instant::now()), disks, initial_disks)),
            gpu_cache,
        }
    }

    pub fn snapshot(&self) -> SystemMetrics {
        let (cpu_pct, mem_used_gb, mem_total_gb, mem_pct) = {
            let mut sys = self.sys.lock().unwrap();
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            let cpu = sys.global_cpu_usage();
            let total_b = sys.total_memory() as f64;
            let used_b = sys.used_memory() as f64;
            let total_gb = (total_b / 1_073_741_824.0 * 10.0).round() / 10.0;
            let used_gb = (used_b / 1_073_741_824.0 * 10.0).round() / 10.0;
            let pct = if total_b > 0.0 {
                ((used_b / total_b) * 100.0) as f32
            } else {
                0.0
            };
            (cpu, used_gb, total_gb, pct)
        };

        // Refresh disk list at most once every 15 seconds (fast & zero stutter)
        let disks = {
            let mut guard = self.disks.lock().unwrap();
            let stale = match guard.0 {
                None => true,
                Some(t) => t.elapsed().as_secs() >= 15,
            };
            if stale {
                guard.1.refresh_list();
                guard.2 = collect_disks(&guard.1);
                guard.0 = Some(Instant::now());
            }
            guard.2.clone()
        };

        // Instant non-blocking read from background GPU cache
        let gpu = self.gpu_cache.lock().unwrap().clone();

        SystemMetrics {
            cpu_pct: (cpu_pct * 10.0).round() / 10.0,
            mem_used_gb,
            mem_total_gb,
            mem_pct: (mem_pct * 10.0).round() / 10.0,
            gpu,
            disks,
        }
    }
}

fn collect_disks(d: &Disks) -> Vec<DiskMetric> {
    let mut list: Vec<DiskMetric> = d
        .list()
        .iter()
        .filter_map(|disk| {
            let total = disk.total_space() as f64;
            if total <= 0.0 {
                return None;
            }
            let free = disk.available_space() as f64;
            let used = (total - free).max(0.0);
            let mount = disk
                .mount_point()
                .to_string_lossy()
                .trim_end_matches('\\')
                .to_string();
            Some(DiskMetric {
                mount: if mount.is_empty() { "Disk".into() } else { mount },
                total_gb: (total / 1_073_741_824.0 * 10.0).round() / 10.0,
                used_gb: (used / 1_073_741_824.0 * 10.0).round() / 10.0,
                free_gb: (free / 1_073_741_824.0 * 10.0).round() / 10.0,
                usage_pct: ((used / total) * 100.0) as f32,
            })
        })
        .collect();
    list.sort_by(|a, b| a.mount.cmp(&b.mount));
    list
}

fn has_nvidia_smi() -> bool {
    Command::new("nvidia-smi")
        .arg("--version")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn query_nvidia_smi() -> GpuMetric {
    if let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            let line = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
            if parts.len() >= 5 {
                return GpuMetric {
                    available: true,
                    name: parts[0].to_string(),
                    usage_pct: parts[1].parse::<f32>().unwrap_or(0.0),
                    temp_c: parts[2].parse::<f32>().ok(),
                    vram_used_mb: parts[3].parse::<f32>().ok(),
                    vram_total_mb: parts[4].parse::<f32>().ok(),
                };
            }
        }
    }
    GpuMetric {
        available: false,
        name: "GPU".to_string(),
        usage_pct: 0.0,
        temp_c: None,
        vram_used_mb: None,
        vram_total_mb: None,
    }
}

fn query_windows_gpu_counter() -> GpuMetric {
    if let Ok(out) = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$c=(Get-Counter '\\GPU Engine(*engtype_3D)\\Utilization Percentage' -ErrorAction SilentlyContinue).CounterSamples; if($c){ [math]::Round(($c | Measure-Object CookedValue -Sum).Sum, 1) } else { -1 }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if let Ok(val) = text.parse::<f32>() {
                if val >= 0.0 {
                    return GpuMetric {
                        available: true,
                        name: "GPU (3D)".to_string(),
                        usage_pct: val.min(100.0),
                        temp_c: None,
                        vram_used_mb: None,
                        vram_total_mb: None,
                    };
                }
            }
        }
    }
    GpuMetric {
        available: false,
        name: "GPU".to_string(),
        usage_pct: 0.0,
        temp_c: None,
        vram_used_mb: None,
        vram_total_mb: None,
    }
}
