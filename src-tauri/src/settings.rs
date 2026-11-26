//! Ajustes guardados y acciones del sistema (elegir carpeta, abrir carpeta…).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    out_dir: String,
    format: String,
    embed_cover: bool,
    square_cover: bool,
    playlist_folder: bool,
    /// Última vez (segundos Unix) que se buscó una versión nueva de yt-dlp.
    ytdlp_checked_at: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            out_dir: String::new(),
            format: "mp3".into(),
            embed_cover: true,
            square_cover: true,
            playlist_folder: true,
            ytdlp_checked_at: 0,
        }
    }
}

fn settings_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?
        .join("ajustes.json"))
}

fn default_dir(app: &AppHandle) -> String {
    let p = app.path();
    p.audio_dir()
        .or_else(|_| p.download_dir())
        .or_else(|_| p.home_dir())
        .map(|d| d.join("Tonada").display().to_string())
        .unwrap_or_default()
}

#[tauri::command]
pub fn load_settings(app: AppHandle) -> Settings {
    let mut s: Settings = settings_file(&app)
        .ok()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if s.out_dir.trim().is_empty() {
        s.out_dir = default_dir(&app);
    }
    s
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    let file = settings_file(&app)?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    std::fs::write(&file, json).map_err(|e| format!("No se pudieron guardar los ajustes: {e}"))
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle, current: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app.dialog().file().set_title("Elige dónde guardar la música");
        if Path::new(&current).is_dir() {
            dialog = dialog.set_directory(&current);
        }
        dialog
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_folder(app: AppHandle, path: String) -> Result<(), String> {
    let _ = std::fs::create_dir_all(&path);
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reveal_file(app: AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_link(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Enlace no permitido".into());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}
