use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub modified: u64,
    pub ext: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubfolderHit {
    pub name: String,
    pub path: String,
    pub parent_label: String,
}

pub fn list_directory(path: &str, max_items: usize) -> Result<Vec<FsEntry>, String> {
    let dir = Path::new(path);
    if !dir.exists() {
        return Err(format!("目录不存在: {}", path));
    }

    let mut entries: Vec<FsEntry> = Vec::new();
    let read_dir = std::fs::read_dir(dir).map_err(|e| e.to_string())?;

    for item in read_dir.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        // Skip system/hidden dotfiles like desktop.ini
        if name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini") || name.starts_with("~$") {
            continue;
        }
        let Ok(meta) = item.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let p = item.path();
        let ext = if is_dir {
            String::new()
        } else {
            p.extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase()
        };

        entries.push(FsEntry {
            name,
            path: p.to_string_lossy().to_string(),
            is_dir,
            modified,
            ext,
        });
    }

    // Directories first, then most recently modified
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| b.modified.cmp(&a.modified))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    entries.truncate(max_items);
    Ok(entries)
}

pub fn search_subfolders(
    roots: &[(String, String)],
    query: &str,
    limit: usize,
) -> Vec<SubfolderHit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }

    const SKIP_DIRS: &[&str] = &[
        "node_modules",
        ".git",
        "target",
        "dist",
        "build",
        ".venv",
        "__pycache__",
        ".android-tools",
        "$recycle.bin",
    ];

    let mut hits: Vec<SubfolderHit> = Vec::new();
    for (root_path, label) in roots {
        if hits.len() >= limit {
            break;
        }
        let p = Path::new(root_path);
        if !p.exists() {
            continue;
        }
        let walker = WalkDir::new(p).max_depth(3).into_iter().filter_entry(|e| {
            if !e.file_type().is_dir() {
                return false;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str())
        });

        for entry in walker.flatten() {
            if entry.depth() == 0 {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let full = entry.path().to_string_lossy().to_string();
            if name.to_lowercase().contains(&q) || full.to_lowercase().contains(&q) {
                hits.push(SubfolderHit {
                    name,
                    path: full,
                    parent_label: label.clone(),
                });
                if hits.len() >= limit {
                    break;
                }
            }
        }
    }

    hits
}

pub fn open_folder_or_file(path: &str) -> Result<(), String> {
    Command::new("explorer.exe")
        .arg(path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn open_in_terminal(path: &str) -> Result<(), String> {
    // Prefer Windows Terminal (wt.exe), fallback to PowerShell
    let wt_res = Command::new("wt.exe")
        .args(["-d", path])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if wt_res.is_ok() {
        return Ok(());
    }
    Command::new("cmd.exe")
        .args(["/C", "start", "powershell.exe", "-NoExit", "-Command", &format!("Set-Location -LiteralPath '{}'", path.replace('\'', "''"))])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn open_in_vscode(path: &str) -> Result<(), String> {
    Command::new("cmd.exe")
        .args(["/C", "code", path])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
