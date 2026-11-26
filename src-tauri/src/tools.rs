//! Componentes externos: yt-dlp (lee YouTube), FFmpeg (convierte el audio) y
//! Deno (YouTube exige ejecutar JavaScript). Se descargan la primera vez desde
//! sus publicaciones oficiales y se guardan en la carpeta de datos de la app.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

use crate::proc;

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

pub fn bin_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("bin");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Busca un programa ya instalado en el sistema.
fn search_path(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    // Las apps de macOS/Linux abiertas desde el escritorio reciben un PATH mínimo.
    for extra in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        if !cfg!(windows) {
            dirs.push(extra.into());
        }
    }
    let file = exe(name);
    dirs.into_iter().map(|d| d.join(&file)).find(|p| p.is_file())
}

pub fn ytdlp_path(app: &AppHandle) -> Result<PathBuf, String> {
    let p = bin_dir(app)?.join(exe("yt-dlp"));
    if p.is_file() {
        Ok(p)
    } else {
        Err("Falta yt-dlp. Cierra y vuelve a abrir Tonada para descargarlo.".into())
    }
}

/// Carpeta con ffmpeg y ffprobe: primero la nuestra y si no, la del sistema.
pub fn ffmpeg_dir(app: &AppHandle) -> Option<PathBuf> {
    let has_both = |d: &Path| d.join(exe("ffmpeg")).is_file() && d.join(exe("ffprobe")).is_file();
    if let Ok(local) = bin_dir(app) {
        if has_both(&local) {
            return Some(local);
        }
    }
    search_path("ffmpeg")
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .filter(|d| has_both(d))
}

pub fn deno_path(app: &AppHandle) -> Option<PathBuf> {
    bin_dir(app)
        .ok()
        .map(|d| d.join(exe("deno")))
        .filter(|p| p.is_file())
        .or_else(|| search_path("deno"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsStatus {
    ytdlp_version: Option<String>,
    ffmpeg: bool,
    deno: bool,
    missing: Vec<String>,
}

#[tauri::command]
pub async fn tools_status(app: AppHandle) -> Result<ToolsStatus, String> {
    let yt = bin_dir(&app)?.join(exe("yt-dlp"));
    let ytdlp_version = if yt.is_file() {
        match proc::output(&yt, &["--version"]).await {
            Ok((out, _, true)) => Some(out.trim().to_string()),
            _ => None,
        }
    } else {
        None
    };
    let ffmpeg = ffmpeg_dir(&app).is_some();
    let deno = deno_path(&app).is_some();
    let mut missing = Vec::new();
    if ytdlp_version.is_none() {
        missing.push("yt-dlp".to_string());
    }
    if !ffmpeg {
        missing.push("ffmpeg".to_string());
    }
    if !deno {
        missing.push("deno".to_string());
    }
    Ok(ToolsStatus { ytdlp_version, ffmpeg, deno, missing })
}

/// De dónde se descarga cada componente.
enum Source {
    /// El archivo descargado ya es el programa.
    Binary { url: String, save_as: String },
    /// Un .zip del que se sacan los archivos con estos nombres
    /// (`*.dll` = todas las bibliotecas que vengan junto al programa).
    Zip { url: String, files: Vec<String> },
}

fn sources(component: &str) -> Result<Vec<Source>, String> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let unsupported = || format!("Tonada no sabe descargar {component} para {os}/{arch}. Instálalo a mano.");
    match component {
        "yt-dlp" => {
            let file = match (os, arch) {
                ("windows", _) => "yt-dlp.exe",
                ("macos", _) => "yt-dlp_macos",
                ("linux", "x86_64") => "yt-dlp_linux",
                ("linux", "aarch64") => "yt-dlp_linux_aarch64",
                _ => return Err(unsupported()),
            };
            Ok(vec![Source::Binary {
                url: format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{file}"),
                save_as: exe("yt-dlp"),
            }])
        }
        "ffmpeg" => match os {
            // Compilación "shared" de yt-dlp/FFmpeg-Builds: 88 MB en lugar de 196 MB.
            "windows" => Ok(vec![Source::Zip {
                url: "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl-shared.zip".into(),
                files: vec![exe("ffmpeg"), exe("ffprobe"), "*.dll".into()],
            }]),
            "macos" | "linux" => {
                let a = match arch {
                    "x86_64" => "amd64",
                    "aarch64" => "arm64",
                    _ => return Err(unsupported()),
                };
                let base = format!("https://ffmpeg.martin-riedl.de/redirect/latest/{os}/{a}/release");
                Ok(vec![
                    Source::Zip { url: format!("{base}/ffmpeg.zip"), files: vec!["ffmpeg".into()] },
                    Source::Zip { url: format!("{base}/ffprobe.zip"), files: vec!["ffprobe".into()] },
                ])
            }
            _ => Err(unsupported()),
        },
        "deno" => {
            let target = match (os, arch) {
                ("windows", _) => "x86_64-pc-windows-msvc",
                ("macos", "aarch64") => "aarch64-apple-darwin",
                ("macos", "x86_64") => "x86_64-apple-darwin",
                ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
                ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
                _ => return Err(unsupported()),
            };
            Ok(vec![Source::Zip {
                url: format!("https://github.com/denoland/deno/releases/latest/download/deno-{target}.zip"),
                files: vec![exe("deno")],
            }])
        }
        _ => Err(format!("Componente desconocido: {component}")),
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetupProgress<'a> {
    component: &'a str,
    stage: &'a str,
    downloaded: u64,
    total: Option<u64>,
}

fn emit_setup(app: &AppHandle, component: &str, stage: &str, downloaded: u64, total: Option<u64>) {
    let _ = app.emit(
        "setup-progress",
        SetupProgress { component, stage, downloaded, total },
    );
}

#[tauri::command]
pub async fn install_tools(app: AppHandle) -> Result<ToolsStatus, String> {
    let dir = bin_dir(&app)?;
    let status = tools_status(app.clone()).await?;
    for component in &status.missing {
        for source in sources(component)? {
            install_source(&app, component, &dir, source).await?;
        }
        emit_setup(&app, component, "done", 0, None);
    }
    tools_status(app).await
}

async fn install_source(app: &AppHandle, component: &str, dir: &Path, source: Source) -> Result<(), String> {
    match source {
        Source::Binary { url, save_as } => {
            let tmp = dir.join(format!("{save_as}.descarga"));
            fetch(app, component, &url, &tmp).await?;
            let dest = dir.join(&save_as);
            std::fs::rename(&tmp, &dest).map_err(|e| format!("No se pudo guardar {save_as}: {e}"))?;
            make_executable(&dest)?;
        }
        Source::Zip { url, files } => {
            let tmp = dir.join(format!("{component}.zip.descarga"));
            fetch(app, component, &url, &tmp).await?;
            emit_setup(app, component, "extracting", 0, None);
            let (zip, out) = (tmp.clone(), dir.to_path_buf());
            let result = tauri::async_runtime::spawn_blocking(move || extract(&zip, &files, &out))
                .await
                .map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&tmp);
            result?;
        }
    }
    Ok(())
}

async fn fetch(app: &AppHandle, component: &str, url: &str, dest: &Path) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Tonada/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("No se pudo descargar {component}: {e}"))?;
    let total = resp.content_length();
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("No se pudo crear {}: {e}", dest.display()))?;
    let mut stream = resp.bytes_stream();
    let mut downloaded = 0u64;
    let mut last: Option<Instant> = None;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Se cortó la descarga de {component}: {e}"))?;
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        downloaded += chunk.len() as u64;
        if last.map_or(true, |t| t.elapsed() >= Duration::from_millis(150)) {
            last = Some(Instant::now());
            emit_setup(app, component, "downloading", downloaded, total);
        }
    }
    file.flush().await.map_err(|e| e.to_string())?;
    emit_setup(app, component, "downloading", downloaded, total);
    Ok(())
}

fn wanted(name: &str, files: &[String]) -> bool {
    files.iter().any(|f| match f.strip_prefix('*') {
        Some(ext) => name.to_ascii_lowercase().ends_with(&ext.to_ascii_lowercase()),
        None => name == f,
    })
}

fn extract(zip_path: &Path, files: &[String], out_dir: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Archivo dañado: {e}"))?;
    let mut found = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if !entry.is_file() {
            continue;
        }
        let full = entry.name().replace('\\', "/");
        let name = full.rsplit('/').next().unwrap_or_default().to_string();
        if name.is_empty() || !wanted(&name, files) {
            continue;
        }
        let dest = out_dir.join(&name);
        let tmp = out_dir.join(format!("{name}.descarga"));
        let mut out = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        drop(out);
        std::fs::rename(&tmp, &dest).map_err(|e| format!("No se pudo guardar {name}: {e}"))?;
        make_executable(&dest)?;
        found.push(name);
    }
    for f in files.iter().filter(|f| !f.starts_with('*')) {
        if !found.contains(f) {
            return Err(format!("No se encontró {f} dentro del archivo descargado."));
        }
    }
    Ok(())
}

fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    let _ = path;
    Ok(())
}

/// Actualiza yt-dlp (YouTube cambia seguido y las versiones viejas dejan de funcionar).
#[tauri::command]
pub async fn update_ytdlp(app: AppHandle) -> Result<String, String> {
    let yt = ytdlp_path(&app)?;
    let (out, err, ok) = proc::output(&yt, &["-U"]).await?;
    let text = format!("{out}\n{err}");
    if let Some(line) = text.lines().find(|l| l.contains("Updated yt-dlp to")) {
        let version = line
            .split_once(" to ")
            .and_then(|(_, rest)| rest.split_whitespace().next())
            .unwrap_or("");
        return Ok(format!("yt-dlp actualizado a {version}"));
    }
    if text.contains("up to date") {
        return Ok("yt-dlp ya está en la última versión".into());
    }
    let last = text
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("Sin respuesta de yt-dlp")
        .to_string();
    if ok {
        Ok(last)
    } else {
        Err(last)
    }
}
