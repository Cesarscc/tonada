//! Lanzar programas externos (yt-dlp) sin ventana de consola y poder detenerlos.

use std::path::Path;
use std::process::Stdio;

use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Prepara un comando con la salida capturada y sin abrir una consola.
pub fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    // Grupo de procesos propio para poder cerrar también a los hijos.
    #[cfg(unix)]
    cmd.process_group(0);
    cmd
}

/// Ejecuta y espera. Devuelve (stdout, stderr, terminó bien).
pub async fn output<S: AsRef<std::ffi::OsStr>>(
    program: &Path,
    args: &[S],
) -> Result<(String, String, bool), String> {
    let out = command(program)
        .args(args)
        .output()
        .await
        .map_err(|e| format!("No se pudo ejecutar {}: {e}", program.display()))?;
    Ok((
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.success(),
    ))
}

/// Cierra un proceso y todos sus hijos (yt-dlp.exe lanza un segundo proceso).
pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}
