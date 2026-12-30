<div align="center">
  <img width="306" height="150" alt="Nitrome Archive Collection" src="img/nitrome_logo.png" />

  # Nitrome Archive Collection

  ![Versión](https://img.shields.io/badge/versión-1.0.0-ff8d22?style=flat-square)
  ![Plataforma](https://img.shields.io/badge/Windows-x64-0078d4?style=flat-square)
  ![Motor](https://img.shields.io/badge/Rust-WebView2-dea584?style=flat-square)
  ![Emulador](https://img.shields.io/badge/Ruffle-WASM-37528c?style=flat-square)
  ![Licencia](https://img.shields.io/badge/Licencia-MIT-4caf50?style=flat-square)

  [Qué tiene](#qué-es-lo-que-tiene) · [Fuentes](#de-dónde-salió-cada-cosa) · [Descargo](#descargo-de-responsabilidad) · [Instalación](#cómo-instalar-y-ejecutar)
</div>

Nitrome Archive Collection es un lanzador de escritorio gratuito para Windows basado en `Nitrome.123`, con interfaz pixel-art fiel a **Nitrome.com**, emulador **Ruffle** embebido y un extractor integrado de **sprites y música** desde archivos `.swf`.

No incluye ningún archivo `.swf` ni datos de juegos protegidos: cada usuario debe añadir sus propios `.swf` obtenidos legalmente en la carpeta `swf/`.

<p align="center">
  <img src="img/demo.gif" alt="Nitrome Archive Collection en acción" width="760" />
</p>

---

## Qué es lo que tiene

| # | Función | Qué hace |
| :-: | :--- | :--- |
| 1 | Ruffle offline integrado | Ejecuta juegos Flash al instante mediante Ruffle WebAssembly embebido dentro del ejecutable, sin instalar plugins ni depender del navegador del sistema. |
| 2 | Pantalla completa | Alterna pantalla completa sin bordes desde el icono pixel-art de la barra de título y sale al instante con `Esc`. |
| 3 | Modo suspender y reanudar | Cambia libremente entre **Juegos**, **Extra** e **Inicio**: congela el juego al abrir Extra, pausa el audio de Extra al volver a Juegos y reanuda donde quedaste. Volver a hacer clic en un juego lo reinicia desde cero. |
| 4 | 23 temas auténticos | Incluye 14 temas clásicos de `Nitrome.123 (proyecto Ruso)` y 9 temas oficiales de `Nitrome.com (con ventana)` divididos con cintas 3D y nombres originales en inglés. |
| 5 | Interfaz pixel-art reactiva | Combobox de idioma, menú contextual, títulos en fuente bitmap HD y buscador se colorean dinámicamente (*palette-swap*) según el tema activo. |
| 6 | Multi-idioma | Soporte completo en **Español**, **English** y **Русский** con búsqueda instantánea en tiempo real. |
| 7 | Ripper recursivo (tag 87) | Panel **Extra** dividido en Sprites y Música capaz de extraer SWFs anidados dentro de `DefineBinaryData` (recuperando recursos ocultos en juegos como *Aquanaut*, *Flash Cat*, *Magic Touch*, *Off The Rails* y *Thin Ice*). |
| 8 | Visor de sprites y portapapeles | Vista de lista o grilla, visor grande estilo Windows Photos (zoom, arrastre y navegación con flechas), descarga inteligente y botón **Copiar en el portapapeles**. |
| 9 | Reproductor de música estilo Winamp | Carátula limpia, nombre y specs (`FMT, kHz, kbps, Stereo/Mono`), barra de progreso con dial de 2 líneas, botón **Repetir** de 3 estados (desactivado / 1 vez / infinito) y soporte para `MP3`, `WAV`, `ADPCM`, `OGG`, `FLAC`, `XM`, `IT`, `S3M`, `MOD`, `MID` y **Nellymoser / Speex** vía `ffmpeg`. |
| 10 | Exportador ZIP inteligente | Botón **ZIP** tanto en **Sprites** (originales o todos como PNG) como en **Música** (OST `>30s` o todo original + `cover.png`). Si solo hay una opción disponible, inicia la descarga al instante sin abrir menú. |
| 11 | Descargas limpias en WebView2 | Las descargas se gestionan vía `fetch` + `Blob` y diálogo nativo de guardado, evitando pantallas en negro o navegación accidental del panel. |
| 12 | Ejecutable nativo e icono dinámico | Servidor HTTP local embebido y ventana ligera con `tao` / `wry`. El icono de la barra de tareas cambia a **azul** al abrir juegos cargados por URL online (ej. *Mutiny*) y vuelve al **rosa** clásico en juegos locales. |

---

## De dónde salió cada cosa

### Base propia y fork

| Qué aporta | Proyecto | Autor |
| :--- | :--- | :--- |
| Estructura original de catálogo, carátulas, descripciones y temas clásicos | `Nitrome.123` (`ver.2013-06a`) | `~druuge~` |
| Fork independiente, interfaz Nitrome.com multi-idioma, navegador Rust/WebView2 y extractor **Extra** | `nitrome-archive-collection` | `tivp` |

### Motores y librerías

| Componente | Herramienta o librería | Licencia / uso |
| :--- | :--- | :--- |
| Emulador Flash embebido | [Ruffle](https://github.com/ruffle-rs/ruffle) (WebAssembly) | MIT / Apache-2.0 |
| Ventana y WebView2 nativo | [`tao`](https://github.com/tauri-apps/tao), [`wry`](https://github.com/tauri-apps/wry) y [`rfd`](https://github.com/PolyMeilex/rfd) | Apache-2.0 / MIT |
| Servidor local y extracción SWF | [`tiny_http`](https://github.com/tiny-http/tiny-http), [`swf`](https://github.com/ruffle-rs/ruffle/tree/master/swf), [`image`](https://github.com/image-rs/image), [`flate2`](https://github.com/rust-lang/flate2) y [`serde`](https://github.com/serde-rs/serde) | MIT / Apache-2.0 |
| Interfaz clásica del catálogo | `jQuery 1.9.1`, `jQuery Mousewheel` y `jScrollPane` | MIT |
| Decodificación y conversión opcional | [FFmpeg](https://ffmpeg.org/) (detectado desde `PATH`) | LGPL / GPL (externo, no embebido) |

---

## Descargo de responsabilidad

Nitrome Archive Collection es una herramienta independiente de código abierto nacida como fork del proyecto comunitario `Nitrome.123`, diseñada para preservar la interfaz clásica y facilitar la inspección local de recursos `.swf` propios.

Las librerías incluidas conservan sus licencias originales MIT y Apache-2.0. Si algún autor detecta un error o desea solicitar cambios, puede abrir un Issue en el repositorio.

> [!IMPORTANT]
> Este repositorio y sus *releases* **NO incluyen, alojan ni distribuyen ningún archivo `.swf` ni material de juego protegido**. Todos los derechos de los juegos, marcas, personajes y gráficos originales pertenecen a Nitrome Ltd. y sus respectivos propietarios.

---

## Cómo instalar y ejecutar

1. Ve a la pestaña **[Releases](https://github.com/tivp/nitrome-archive-collection/releases/tag/v1.0.0)**.
2. Descarga **`Nitrome-Archive-Collection-v1.0.0-win64-portable.zip`** y extráelo en una carpeta.
3. Coloca tus propios archivos `.swf` dentro de la subcarpeta `swf/` respetando las rutas esperadas por `index.html`.
4. Ejecuta **`Nitrome Archive Collection.exe`**.

> [!TIP]
> Para reproducir audio **Nellymoser / Speex** o convertir pistas entre `MP3` y `WAV`, instala `ffmpeg` y asegúrate de tenerlo disponible en tu `PATH`.

### Compilar desde el código fuente

Requisitos: **Rust** (toolchain MSVC en Windows) y **WebView2 Runtime** (incluido en Windows 10/11).

```powershell
cargo build --release --manifest-path nitrome-browser/Cargo.toml
Copy-Item -Force nitrome-browser/target/release/nitrome-browser.exe "nitrome-browser/target/release/Nitrome Archive Collection.exe"
```

Para ejecutar solo el servidor HTTP local durante desarrollo:

```powershell
cargo run --manifest-path nitrome-browser/Cargo.toml -- --serve-only=18080
```

---

## Licencia

Distribuido bajo la licencia [MIT](LICENSE). Los archivos embebidos de Ruffle en `nitrome-browser/assets/ruffle/` conservan sus licencias originales Apache-2.0 / MIT.
