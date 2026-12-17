use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemStat {
    pub id: String,
    pub kind: String,
    pub clicks: i64,
    pub last_used: i64,
    pub pinned: bool,
    pub hidden: bool,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderPortal {
    pub id: String,
    pub path: String,
    pub label: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSettings {
    pub monitor_index: usize,
    pub hide_desktop_icons: bool,
    pub bg_opacity: f64,
    pub compact_mode: bool,
    #[serde(default = "default_true")]
    pub show_wallpaper: bool,
    #[serde(default = "default_blur")]
    pub wallpaper_blur: f64,
}

fn default_true() -> bool {
    true
}

fn default_blur() -> f64 {
    4.0
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            monitor_index: 0,
            hide_desktop_icons: true,
            bg_opacity: 0.42,
            compact_mode: false,
            show_wallpaper: true,
            wallpaper_blur: 4.0,
        }
    }
}

pub struct AppDb {
    conn: Mutex<Connection>,
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl AppDb {
    pub fn open() -> Result<Self, String> {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        let dir = base.join("DeskFlow");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let db_path = dir.join("deskflow.db");

        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS item_stats (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL DEFAULT 'app',
                clicks INTEGER NOT NULL DEFAULT 0,
                last_used INTEGER NOT NULL DEFAULT 0,
                pinned INTEGER NOT NULL DEFAULT 0,
                hidden INTEGER NOT NULL DEFAULT 0,
                category TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS portals (
                id TEXT PRIMARY KEY,
                path TEXT UNIQUE NOT NULL,
                label TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS custom_apps (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                target TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT '自定义'
            );
            ",
        )
        .map_err(|e| e.to_string())?;

        let db = Self {
            conn: Mutex::new(conn),
        };
        db.seed_default_portals();
        Ok(db)
    }

    fn seed_default_portals(&self) {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM portals", [], |r| r.get(0))
            .unwrap_or(0);
        if count > 0 {
            return;
        }
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        let candidates = [
            ("desktop", format!("{}\\Desktop", home), "桌面"),
            ("downloads", format!("{}\\Downloads", home), "下载"),
            ("documents", format!("{}\\Documents", home), "文档"),
        ];
        for (idx, (id, path, label)) in candidates.iter().enumerate() {
            if std::path::Path::new(path).exists() {
                let _ = conn.execute(
                    "INSERT OR IGNORE INTO portals (id, path, label, sort_order) VALUES (?1, ?2, ?3, ?4)",
                    params![id, path, label, idx as i64],
                );
            }
        }
    }

    pub fn record_click(&self, id: &str, kind: &str) -> Result<ItemStat, String> {
        let conn = self.conn.lock().unwrap();
        let ts = now_secs();
        conn.execute(
            "
            INSERT INTO item_stats (id, kind, clicks, last_used, pinned, hidden, category)
            VALUES (?1, ?2, 1, ?3, 0, 0, '')
            ON CONFLICT(id) DO UPDATE SET
                clicks = clicks + 1,
                last_used = ?3
            ",
            params![id, kind, ts],
        )
        .map_err(|e| e.to_string())?;

        conn.query_row(
            "SELECT id, kind, clicks, last_used, pinned, hidden, category FROM item_stats WHERE id = ?1",
            params![id],
            |r| {
                Ok(ItemStat {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    clicks: r.get(2)?,
                    last_used: r.get(3)?,
                    pinned: r.get::<_, i64>(4)? != 0,
                    hidden: r.get::<_, i64>(5)? != 0,
                    category: r.get(6)?,
                })
            },
        )
        .map_err(|e| e.to_string())
    }

    pub fn toggle_pin(&self, id: &str, kind: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap();
        let current: i64 = conn
            .query_row(
                "SELECT pinned FROM item_stats WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let next = if current == 0 { 1 } else { 0 };
        conn.execute(
            "
            INSERT INTO item_stats (id, kind, clicks, last_used, pinned, hidden, category)
            VALUES (?1, ?2, 0, 0, ?3, 0, '')
            ON CONFLICT(id) DO UPDATE SET pinned = ?3
            ",
            params![id, kind, next],
        )
        .map_err(|e| e.to_string())?;
        Ok(next != 0)
    }

    pub fn set_hidden(&self, id: &str, kind: &str, hidden: bool) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let h = if hidden { 1 } else { 0 };
        conn.execute(
            "
            INSERT INTO item_stats (id, kind, clicks, last_used, pinned, hidden, category)
            VALUES (?1, ?2, 0, 0, 0, ?3, '')
            ON CONFLICT(id) DO UPDATE SET hidden = ?3
            ",
            params![id, kind, h],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn all_stats(&self) -> HashMap<String, ItemStat> {
        let conn = self.conn.lock().unwrap();
        let mut map = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, kind, clicks, last_used, pinned, hidden, category FROM item_stats",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(ItemStat {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    clicks: r.get(2)?,
                    last_used: r.get(3)?,
                    pinned: r.get::<_, i64>(4)? != 0,
                    hidden: r.get::<_, i64>(5)? != 0,
                    category: r.get(6)?,
                })
            }) {
                for row in rows.flatten() {
                    map.insert(row.id.clone(), row);
                }
            }
        }
        map
    }

    pub fn list_portals(&self) -> Vec<FolderPortal> {
        let conn = self.conn.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) =
            conn.prepare("SELECT id, path, label, sort_order FROM portals ORDER BY sort_order ASC")
        {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(FolderPortal {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    label: r.get(2)?,
                    sort_order: r.get(3)?,
                })
            }) {
                for row in rows.flatten() {
                    out.push(row);
                }
            }
        }
        out
    }

    pub fn add_portal(&self, path: &str, label: &str) -> Result<FolderPortal, String> {
        let conn = self.conn.lock().unwrap();
        let id = format!("p_{}", now_secs());
        let max_order: i64 = conn
            .query_row("SELECT COALESCE(MAX(sort_order), -1) FROM portals", [], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        let order = max_order + 1;
        conn.execute(
            "INSERT OR REPLACE INTO portals (id, path, label, sort_order) VALUES (?1, ?2, ?3, ?4)",
            params![id, path, label, order],
        )
        .map_err(|e| e.to_string())?;
        Ok(FolderPortal {
            id,
            path: path.to_string(),
            label: label.to_string(),
            sort_order: order,
        })
    }

    pub fn remove_portal(&self, id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM portals WHERE id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_custom_app(&self, name: &str, target: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let id = format!("custom::{}", target.to_lowercase());
        conn.execute(
            "INSERT OR REPLACE INTO custom_apps (id, name, target, category) VALUES (?1, ?2, ?3, '自定义')",
            params![id, name, target],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn list_custom_apps(&self) -> Vec<(String, String, String)> {
        let conn = self.conn.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare("SELECT id, name, target FROM custom_apps") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))) {
                for row in rows.flatten() {
                    out.push(row);
                }
            }
        }
        out
    }

    pub fn load_settings(&self) -> UserSettings {
        let conn = self.conn.lock().unwrap();
        let raw: Result<String, _> = conn.query_row(
            "SELECT value FROM settings WHERE key = 'user_settings'",
            [],
            |r| r.get(0),
        );
        match raw {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => UserSettings::default(),
        }
    }

    pub fn save_settings(&self, settings: &UserSettings) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(settings).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('user_settings', ?1)",
            params![json],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Top frequently opened folders (kind == 'folder')
    pub fn top_folders(&self, limit: usize) -> Vec<ItemStat> {
        let conn = self.conn.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, kind, clicks, last_used, pinned, hidden, category
             FROM item_stats
             WHERE kind = 'folder' AND clicks > 0 AND hidden = 0
             ORDER BY pinned DESC, clicks DESC, last_used DESC
             LIMIT ?1",
        ) {
            if let Ok(rows) = stmt.query_map(params![limit as i64], |r| {
                Ok(ItemStat {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    clicks: r.get(2)?,
                    last_used: r.get(3)?,
                    pinned: r.get::<_, i64>(4)? != 0,
                    hidden: r.get::<_, i64>(5)? != 0,
                    category: r.get(6)?,
                })
            }) {
                for row in rows.flatten() {
                    out.push(row);
                }
            }
        }
        out
    }
}

pub fn compute_frecency(clicks: i64, last_used: i64, pinned: bool) -> f64 {
    let now = now_secs();
    let age_hours = ((now - last_used).max(0) as f64) / 3600.0;
    let recency_bonus = if last_used == 0 {
        0.0
    } else if age_hours < 24.0 {
        40.0
    } else if age_hours < 72.0 {
        22.0
    } else if age_hours < 168.0 {
        10.0
    } else {
        3.0
    };
    let pin_bonus = if pinned { 1_000_000.0 } else { 0.0 };
    pin_bonus + (clicks as f64) * 12.0 + recency_bonus
}
