//! Buscar canciones y descargarlas con yt-dlp, avisando el progreso a la ventana.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

use crate::{proc, tools};

/// Descargas en marcha: id de la tarea -> pid de yt-dlp.
#[derive(Default)]
pub struct Jobs {
    running: Mutex<HashMap<String, u32>>,
    cancelled: Mutex<HashSet<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    id: String,
    url: String,
    title: String,
    channel: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// "video", "playlist" o "search".
    kind: &'static str,
    title: String,
    channel: Option<String>,
    entries: Vec<Entry>,
}

/// Si parece un enlace, lo devuelve completo (con https://).
fn normalize_url(q: &str) -> Option<String> {
    if q.contains(char::is_whitespace) {
        return None;
    }
    if q.starts_with("http://") || q.starts_with("https://") {
        return Some(q.to_string());
    }
    let hosts = ["www.", "youtube.com", "youtu.be", "m.youtube.com", "music.youtube.com"];
    hosts
        .iter()
        .any(|h| q.starts_with(h))
        .then(|| format!("https://{q}"))
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn entry_from(v: &Value) -> Option<Entry> {
    let id = text(v, "id")?;
    let title = text(v, "title").unwrap_or_else(|| id.clone());
    if matches!(title.as_str(), "[Private video]" | "[Deleted video]") {
        return None;
    }
    let url = text(v, "webpage_url")
        .or_else(|| text(v, "url"))
        .filter(|u| u.starts_with("http"))
        .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={id}"));
    let is_youtube = url.contains("youtube.com") || url.contains("youtu.be");
    let thumbnail = if is_youtube && id.len() == 11 {
        Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"))
    } else {
        text(v, "thumbnail").or_else(|| {
            v.get("thumbnails")
                .and_then(Value::as_array)
                .and_then(|t| t.last())
                .and_then(|t| text(t, "url"))
        })
    };
    Some(Entry {
        channel: text(v, "channel").or_else(|| text(v, "uploader")),
        duration: v.get("duration").and_then(Value::as_f64),
        id,
        url,
        title,
        thumbnail,
    })
}

fn js_runtime_args(app: &AppHandle) -> Vec<String> {
    match tools::deno_path(app) {
        Some(d) => vec!["--js-runtimes".into(), format!("deno:{}", d.display())],
        None => vec![],
    }
}

/// Lee los datos de un enlace (video o lista) o busca por nombre.
#[tauri::command]
pub async fn fetch_info(app: AppHandle, query: String, playlist: bool) -> Result<Info, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("Escribe un enlace o el nombre de una canción.".into());
    }
    let (target, search) = match normalize_url(q) {
        Some(url) => (url, false),
        None => (format!("ytsearch15:{q}"), true),
    };
    let yt = tools::ytdlp_path(&app)?;
    let mut args: Vec<String> = ["-J", "--flat-playlist", "--no-warnings", "--encoding", "utf-8"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.push(if playlist { "--yes-playlist" } else { "--no-playlist" }.into());
    args.extend(js_runtime_args(&app));
    args.push("--".into());
    args.push(target);

    let (out, err, ok) = proc::output(&yt, &args).await?;
    if !ok {
        return Err(friendly_error(&err));
    }
    let v: Value = serde_json::from_str(out.trim())
        .map_err(|_| "No se pudo leer la respuesta de yt-dlp.".to_string())?;

    let is_list = v.get("_type").and_then(Value::as_str) == Some("playlist");
    let entries: Vec<Entry> = if is_list {
        v.get("entries")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(entry_from).collect())
            .unwrap_or_default()
    } else {
        entry_from(&v).into_iter().collect()
    };
    if entries.is_empty() {
        return Err(if search {
            "No se encontraron canciones con ese nombre.".into()
        } else {
            "No se encontró nada para descargar en ese enlace.".into()
        });
    }
    let kind = match (search, is_list) {
        (true, _) => "search",
        (false, true) => "playlist",
        (false, false) => "video",
    };
    let title = if search {
        format!("Resultados para «{q}»")
    } else {
        text(&v, "title").unwrap_or_else(|| "Sin título".into())
    };
    Ok(Info {
        kind,
        title,
        channel: text(&v, "channel").or_else(|| text(&v, "uploader")),
        entries,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    id: String,
    url: String,
    /// "mp3", "m4a", "original", "flac" o "wav".
    format: String,
    out_dir: String,
    subfolder: Option<String>,
    embed_cover: bool,
    square_cover: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress<'a> {
    id: &'a str,
    /// "downloading" o "processing" (convirtiendo, poniendo la portada…).
    stage: &'a str,
    downloaded: Option<f64>,
    total: Option<f64>,
    speed: Option<f64>,
    eta: Option<f64>,
}

#[derive(Serialize)]
pub struct Finished {
    file: Option<String>,
}

/// Quita caracteres que no se pueden usar en nombres de carpeta.
fn sanitize(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c })
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches(|c: char| c == '.' || c == ' ');
    clean.chars().take(100).collect()
}

fn push(args: &mut Vec<String>, items: &[&str]) {
    args.extend(items.iter().map(|s| s.to_string()));
}

fn build_args(req: &DownloadRequest, home: &Path, temp: &Path, ffmpeg: &Path, js: Vec<String>) -> Vec<String> {
    let mut a = Vec::new();
    push(&mut a, &["--newline", "--no-playlist", "--no-simulate", "--progress", "--no-mtime"]);
    push(&mut a, &["--encoding", "utf-8"]);
    push(&mut a, &[
        "--progress-template",
        "download:[tonada] %(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes,progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s",
        "--progress-template",
        "postprocess:[tonadapp] %(progress.postprocessor)s|%(progress.status)s",
        "--print",
        "after_move:[tonadafile] %(filepath)s",
    ]);
    a.push("--ffmpeg-location".into());
    a.push(ffmpeg.display().to_string());
    a.extend(js);
    a.push("-P".into());
    a.push(format!("home:{}", home.display()));
    a.push("-P".into());
    a.push(format!("temp:{}", temp.display()));
    push(&mut a, &["-o", "%(title)s.%(ext)s"]);

    // YouTube entrega como máximo ~160 kbps en Opus o 128 kbps en AAC.
    // "original" y "m4a" guardan ese audio tal cual; el resto lo convierte.
    // Se prefiere estéreo: algunos videos traen además audio envolvente 5.1.
    const BEST: &str = "bestaudio[audio_channels<=?2]/bestaudio/best";
    const BEST_M4A: &str = "bestaudio[ext=m4a][audio_channels<=?2]/bestaudio[ext=m4a]/bestaudio/best";
    match req.format.as_str() {
        "original" => push(&mut a, &["-f", BEST, "-x"]),
        "m4a" => push(&mut a, &["-f", BEST_M4A, "-x", "--audio-format", "m4a", "--audio-quality", "0"]),
        "flac" => push(&mut a, &["-f", BEST, "-x", "--audio-format", "flac"]),
        "wav" => push(&mut a, &["-f", BEST, "-x", "--audio-format", "wav"]),
        _ => push(&mut a, &["-f", BEST, "-x", "--audio-format", "mp3", "--audio-quality", "320K"]),
    }

    // Título, artista, fecha… "Artista - Canción" se reparte en sus campos.
    // En la etiqueta (no en el nombre del archivo) se quitan "(Official Video)", "[Letra]"…
    push(&mut a, &[
        "--embed-metadata",
        "--parse-metadata",
        r"title:^(?P<meta_artist>.+?) [-–—] (?P<meta_title>.+)$",
        "--replace-in-metadata",
        "meta_title",
        r"(?i)\s*[\(\[][^\)\]]*\b(official|oficial|video|videoclip|audio|lyrics?|letra|visuali[sz]er|hd|4k)\b[^\)\]]*[\)\]]",
        "",
    ]);

    if req.embed_cover && req.format != "wav" {
        push(&mut a, &["--embed-thumbnail", "--convert-thumbnails", "jpg"]);
        if req.square_cover {
            push(&mut a, &[
                "--ppa",
                "ThumbnailsConvertor+FFmpeg_o:-c:v mjpeg -vf crop=\"'if(gt(ih,iw),iw,ih)':'if(gt(iw,ih),ih,iw)'\"",
            ]);
        }
    }
    a.push("--".into());
    a.push(req.url.clone());
    a
}

fn num(s: Option<&&str>) -> Option<f64> {
    s.and_then(|s| s.trim().parse::<f64>().ok())
}

async fn collect_errors<R: AsyncRead + Unpin>(stream: R) -> String {
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::new();
    let mut errors = Vec::new();
    let mut last = String::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf).trim().to_string();
                if line.starts_with("ERROR") {
                    errors.push(line);
                } else if !line.is_empty() {
                    last = line;
                }
            }
        }
    }
    if errors.is_empty() {
        last
    } else {
        errors.join("\n")
    }
}

#[tauri::command]
pub async fn download(app: AppHandle, jobs: State<'_, Jobs>, req: DownloadRequest) -> Result<Finished, String> {
    let yt = tools::ytdlp_path(&app)?;
    let ffmpeg = tools::ffmpeg_dir(&app).ok_or("Falta FFmpeg. Cierra y vuelve a abrir Tonada para descargarlo.")?;

    let mut home = PathBuf::from(&req.out_dir);
    if let Some(sub) = req.subfolder.as_deref().map(sanitize).filter(|s| !s.is_empty()) {
        home.push(sub);
    }
    std::fs::create_dir_all(&home)
        .map_err(|e| format!("No se pudo crear la carpeta {}: {e}", home.display()))?;

    // Los archivos a medio bajar van a una carpeta temporal propia de esta tarea.
    let safe_id: String = req.id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let temp = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("temporal")
        .join(if safe_id.is_empty() { "tarea".to_string() } else { safe_id });
    std::fs::create_dir_all(&temp).map_err(|e| e.to_string())?;

    let args = build_args(&req, &home, &temp, &ffmpeg, js_runtime_args(&app));
    let mut child = proc::command(&yt)
        .args(&args)
        .spawn()
        .map_err(|e| format!("No se pudo iniciar yt-dlp: {e}"))?;

    let pid = child.id().unwrap_or(0);
    jobs.running.lock().unwrap().insert(req.id.clone(), pid);
    // Si se canceló mientras arrancaba.
    if jobs.cancelled.lock().unwrap().contains(&req.id) {
        proc::kill_tree(pid);
    }

    let stdout = child.stdout.take().ok_or("Sin salida de yt-dlp")?;
    let stderr = child.stderr.take().ok_or("Sin salida de yt-dlp")?;
    let errors_task = tauri::async_runtime::spawn(collect_errors(stderr));

    let emit = |stage: &str, parts: &[&str]| {
        let _ = app.emit(
            "download-progress",
            Progress {
                id: &req.id,
                stage,
                downloaded: num(parts.get(1)),
                total: num(parts.get(2)),
                speed: num(parts.get(3)),
                eta: num(parts.get(4)),
            },
        );
    };

    let mut file = None;
    let mut reader = BufReader::new(stdout);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf).trim().to_string();
        if let Some(rest) = line.strip_prefix("[tonada] ") {
            let parts: Vec<&str> = rest.split('|').collect();
            let stage = if parts.first() == Some(&"finished") { "processing" } else { "downloading" };
            emit(stage, &parts);
        } else if line.starts_with("[tonadapp] ") {
            emit("processing", &[]);
        } else if let Some(path) = line.strip_prefix("[tonadafile] ") {
            file = Some(path.trim().to_string());
        }
    }

    let status = child.wait().await;
    let errors = errors_task.await.unwrap_or_default();
    jobs.running.lock().unwrap().remove(&req.id);
    let was_cancelled = jobs.cancelled.lock().unwrap().remove(&req.id);
    let _ = std::fs::remove_dir_all(&temp);

    if was_cancelled {
        return Err("cancelado".into());
    }
    match status {
        Ok(s) if s.success() => Ok(Finished { file }),
        _ => Err(friendly_error(&errors)),
    }
}

#[tauri::command]
pub async fn cancel_download(jobs: State<'_, Jobs>, id: String) -> Result<(), String> {
    jobs.cancelled.lock().unwrap().insert(id.clone());
    let pid = jobs.running.lock().unwrap().get(&id).copied();
    if let Some(pid) = pid {
        tauri::async_runtime::spawn_blocking(move || proc::kill_tree(pid))
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Traduce los errores más comunes de yt-dlp a algo entendible.
pub fn friendly_error(raw: &str) -> String {
    let low = raw.to_lowercase();
    let known = [
        (&["confirm your age", "age-restricted", "inappropriate for some users"][..],
         "Este video tiene restricción de edad y YouTube no deja descargarlo sin iniciar sesión."),
        (&["not a bot"][..],
         "YouTube pidió confirmar que no eres un robot. Espera un rato y actualiza yt-dlp en Ajustes."),
        (&["private video"][..], "Es un video privado."),
        (&["members-only", "join this channel"][..], "Es un video solo para miembros del canal."),
        (&["live event will begin", "premieres in"][..], "Ese video todavía no se ha estrenado."),
        (&["video unavailable", "video is unavailable", "video is not available", "has been removed", "incomplete youtube id"][..],
         "El video no está disponible (borrado, privado o bloqueado en tu país)."),
        (&["http error 403", "forbidden"][..],
         "YouTube rechazó la descarga. Actualiza yt-dlp en Ajustes y vuelve a intentarlo."),
        (&["getaddrinfo", "failed to resolve", "timed out", "network is unreachable", "connection refused"][..],
         "No hay conexión a internet o YouTube no responde."),
        (&["unsupported url", "is not a valid url"][..], "Ese enlace no es compatible."),
        (&["no space left"][..], "No queda espacio en el disco."),
    ];
    for (needles, message) in known {
        if needles.iter().any(|n| low.contains(n)) {
            return message.to_string();
        }
    }
    let line = raw
        .lines()
        .rev()
        .find(|l| l.starts_with("ERROR"))
        .or_else(|| raw.lines().rev().find(|l| !l.trim().is_empty()))
        .unwrap_or("Error desconocido de yt-dlp.");
    line.trim_start_matches("ERROR:").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_enlaces() {
        assert_eq!(normalize_url("youtu.be/abc").as_deref(), Some("https://youtu.be/abc"));
        assert_eq!(normalize_url("https://x.com/a").as_deref(), Some("https://x.com/a"));
        assert_eq!(normalize_url("bad bunny"), None);
        assert_eq!(normalize_url("despacito"), None);
    }

    #[test]
    fn limpia_nombres_de_carpeta() {
        assert_eq!(sanitize("Mix: lo mejor / 2024?"), "Mix lo mejor 2024");
        assert_eq!(sanitize("..."), "");
    }

    #[test]
    fn traduce_errores() {
        assert!(friendly_error("ERROR: [youtube] x: Video unavailable").contains("no está disponible"));
        assert!(friendly_error("[youtube] x: This video is unavailable").contains("no está disponible"));
        assert_eq!(friendly_error("ERROR: algo raro"), "algo raro");
    }
}
