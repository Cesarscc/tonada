<p align="center">
  <img src="src/logo.svg" width="96" alt="Tonada" />
</p>

<h1 align="center">Tonada</h1>

<p align="center">
  Aplicación de escritorio gratuita para descargar el audio de YouTube en buena calidad.<br />
  Windows · macOS · Linux — hecha en Rust con <a href="https://tauri.app">Tauri</a>.
</p>

---

## Qué hace

- Pega un enlace de **YouTube o YouTube Music**, o escribe el nombre de una canción para buscarla.
- Descarga **canciones sueltas o listas completas**, eligiendo cuáles de la lista quieres.
- Formatos: **MP3 320 kbps**, **M4A** (AAC original), **Original** (Opus, la máxima fidelidad), **FLAC** y **WAV**.
- Pone la **portada** (recortada en cuadrado, como un disco) y los datos de la canción: título, artista, fecha.
- Cola de descargas con progreso, velocidad y tiempo restante; dos descargas a la vez.
- Se mantiene al día sola: busca una versión nueva de yt-dlp cada 3 días (YouTube cambia seguido).

## Descargar e instalar

Entra a **[Releases](https://github.com/Cesarscc/tonada/releases/latest)** y baja el archivo de tu sistema:

| Sistema | Archivo |
| --- | --- |
| Windows 10/11 | `Tonada_x.y.z_x64-setup.exe` |
| macOS con chip Apple (M1, M2, M3, M4) | `Tonada_x.y.z_aarch64.dmg` |
| macOS con Intel | `Tonada_x.y.z_x64.dmg` |
| Linux (cualquier distribución) | `Tonada_x.y.z_amd64.AppImage` |
| Ubuntu / Debian | `Tonada_x.y.z_amd64.deb` |
| Fedora / openSUSE | `Tonada-x.y.z-1.x86_64.rpm` |

### Windows

Abre el `.exe` y sigue los pasos (no pide permisos de administrador).
Si aparece **«Windows protegió su PC»**, pulsa **Más información → Ejecutar de todas formas**.
Sale porque el instalador no está firmado con un certificado de pago; el código está aquí para que cualquiera lo revise.

### macOS

Abre el `.dmg` y arrastra **Tonada** a **Aplicaciones**. Como la app no está firmada por Apple, la primera vez macOS la bloquea
(«no se puede abrir» o «está dañada»). Para abrirla, ejecuta esto una vez en la Terminal:

```sh
xattr -cr /Applications/Tonada.app
```

o ve a **Ajustes del Sistema → Privacidad y seguridad** y pulsa **Abrir de todas formas**.

### Linux

```sh
chmod +x Tonada_*.AppImage && ./Tonada_*.AppImage     # AppImage
sudo apt install ./Tonada_*_amd64.deb                  # Ubuntu / Debian
sudo dnf install ./Tonada-*.x86_64.rpm                 # Fedora
```

## Primer uso

La primera vez, Tonada descarga desde sus páginas oficiales los programas que hacen el trabajo (unos 150 MB, solo una vez):

- **[yt-dlp](https://github.com/yt-dlp/yt-dlp)**: lee YouTube y baja el audio.
- **[FFmpeg](https://ffmpeg.org)**: convierte el audio y pone la portada. Si ya lo tienes instalado, usa el tuyo.
- **[Deno](https://deno.com)**: YouTube exige ejecutar JavaScript para entregar el audio.

Se guardan en la carpeta de datos de la app:

- Windows: `%LOCALAPPDATA%\io.github.cesarscc.tonada\bin`
- macOS: `~/Library/Application Support/io.github.cesarscc.tonada/bin`
- Linux: `~/.local/share/io.github.cesarscc.tonada/bin`

La música se guarda por defecto en tu carpeta **Música → Tonada**; puedes cambiarla abajo en la ventana o en Ajustes.

## Sobre la calidad

YouTube entrega el audio, como mucho, en **Opus de ~160 kbps** o **AAC de 128 kbps** (256 kbps solo con YouTube Premium).
Ningún programa puede sacar más calidad de la que YouTube envía:

- **Original** y **M4A** guardan ese audio tal cual, sin volver a comprimirlo: es la máxima fidelidad.
- **MP3 320 kbps** convierte el audio para que funcione en cualquier reproductor, celular o auto. La diferencia con el original es inaudible para casi todos.
- **FLAC** y **WAV** no suenan mejor que el original; sirven si un programa (por ejemplo, de edición o de DJ) pide esos formatos.

## Problemas comunes

| Mensaje | Qué hacer |
| --- | --- |
| «YouTube rechazó la descarga» | Ajustes → **Buscar actualización** y vuelve a intentarlo. |
| «Confirma que no eres un robot» | Espera un rato. Pasa sobre todo con VPN o muchas descargas seguidas. |
| «Restricción de edad» | YouTube no permite bajar esos videos sin iniciar sesión. |
| Se queda en «Preparando…» | Las listas largas tardan en leerse; si pasa con una sola canción, revisa tu conexión. |

## Desarrollo

Necesitas:

- [Rust](https://rustup.rs) (estable) y [Node.js](https://nodejs.org) 22 con [pnpm](https://pnpm.io).
- **Windows**: Visual Studio Build Tools con «Desarrollo para el escritorio con C++» y WebView2 (ya viene en Windows 11).
- **macOS**: `xcode-select --install`.
- **Linux**: `sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf build-essential`.

```sh
pnpm install
pnpm tauri dev      # abre la app en modo desarrollo
pnpm tauri build    # crea el instalador en src-tauri/target/release/bundle
```

Estructura:

```
src/                 interfaz (HTML, CSS y JavaScript, sin compilar)
src-tauri/src/
  main.rs            arranque de la app y comandos
  tools.rs           descarga y actualización de yt-dlp, FFmpeg y Deno
  jobs.rs            búsqueda, descargas con progreso y cancelación
  settings.rs        ajustes y acciones del sistema (carpetas, enlaces)
  proc.rs            lanzar y detener procesos sin ventana de consola
.github/workflows/   compilación y publicación automática
```

## Publicar una versión nueva

1. Cambia `version` en `src-tauri/Cargo.toml` (por ejemplo, `0.2.0`).
2. Sube el cambio y una etiqueta con esa versión:

   ```sh
   git commit -am "Versión 0.2.0"
   git tag v0.2.0
   git push origin main --tags
   ```

3. GitHub Actions arma los instaladores de Windows, macOS y Linux (unos 15 minutos) y crea la versión en **Releases**.

## ¿Cuesta algo?

No. Todo lo que usa Tonada es gratuito y de código abierto, y GitHub Actions es gratis para repositorios públicos.
Lo único opcional que cuesta es **firmar los instaladores** para que Windows y macOS no muestren la advertencia:

| Opcional | Precio aproximado |
| --- | --- |
| Firma para macOS (Apple Developer Program) | 99 USD al año |
| Firma para Windows (Azure Trusted Signing o certificado OV) | desde ~10 USD al mes |

## Aviso legal

Tonada es una herramienta. Úsala solo con audio que tengas permiso de guardar: tu propio contenido,
obras con licencia libre (Creative Commons, dominio público) o con autorización del autor.
Descargar contenido protegido puede ir contra los derechos de autor y las condiciones de uso de YouTube;
cada persona es responsable de cómo la usa. Tonada no está afiliada a YouTube ni a Google.

## Licencias

- Tonada: [MIT](LICENSE).
- yt-dlp: [Unlicense](https://github.com/yt-dlp/yt-dlp/blob/master/LICENSE) · FFmpeg: [GPL](https://ffmpeg.org/legal.html) · Deno: [MIT](https://github.com/denoland/deno/blob/main/LICENSE.md).
  No van incluidos en el instalador: la app los descarga de sus publicaciones oficiales.
