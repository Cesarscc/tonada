<p align="center">
  <img src="src/logo.svg" width="88" alt="Tonada" />
</p>

<h1 align="center">Tonada</h1>

<p align="center">Descarga el audio de YouTube en buena calidad. Para Windows, macOS y Linux.</p>

## Qué hace

- Descarga canciones y listas de YouTube y YouTube Music: pega el enlace o busca por nombre.
- Formatos: MP3 (320 kbps), M4A, Opus (original), FLAC y WAV.
- Guarda la portada y los datos de la canción (título y artista).

## Descargar

Baja el instalador de tu sistema en **[Releases](https://github.com/Cesarscc/tonada/releases/latest)**:

- **Windows:** `Tonada_x.y.z_x64-setup.exe`
- **macOS:** `.dmg` (`aarch64` para chips Apple, `x64` para Intel)
- **Linux:** `.AppImage`, `.deb` o `.rpm`

La primera vez que se abre, descarga sus componentes (unos 150 MB).

> Los instaladores no están firmados. En Windows, si aparece «Windows protegió su PC», pulsa
> **Más información → Ejecutar de todas formas**. En macOS, ejecuta `xattr -cr /Applications/Tonada.app` antes de abrirla.

## Hecho con

- **[Rust](https://www.rust-lang.org) + [Tauri 2](https://tauri.app):** la aplicación de escritorio y la lógica de descarga.
- **HTML, CSS y JavaScript:** la interfaz.
- **[yt-dlp](https://github.com/yt-dlp/yt-dlp):** obtiene el audio de YouTube.
- **[FFmpeg](https://ffmpeg.org):** convierte el audio y añade la portada.
- **[Deno](https://deno.com):** ejecuta el JavaScript que exige YouTube.

yt-dlp, FFmpeg y Deno no vienen en el instalador: la app los descarga de sus publicaciones oficiales.

## Compilar

Requiere Rust, Node.js 22, pnpm y los [requisitos de Tauri](https://tauri.app/start/prerequisites/).

```sh
pnpm install
pnpm tauri dev     # abrir en modo desarrollo
pnpm tauri build   # generar el instalador
```

## Contribuir

Los cambios se proponen con un *pull request* y solo se incorporan con la aprobación del autor.
Las nuevas versiones las publica únicamente el autor.

## Aviso legal

Descarga solo contenido que tengas derecho a guardar. Tonada no está afiliada a YouTube ni a Google.

## Licencia

[MIT](LICENSE)
