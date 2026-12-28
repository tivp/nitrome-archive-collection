# Nitrome Archive Collection

![Release](https://img.shields.io/badge/release-v1.0.0-ff8d22?style=flat-square)
![Platform](https://img.shields.io/badge/platform-Windows%20x64-0078d4?style=flat-square)
![Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20WebView2-dea584?style=flat-square)
![Ruffle](https://img.shields.io/badge/emulator-Ruffle%20WASM-37528c?style=flat-square)
![License](https://img.shields.io/badge/license-MIT-4caf50?style=flat-square)

Lanzador de escritorio, interfaz pixel-art inspirada en **Nitrome.com** y extractor multimedia de SWF (**sprites + música**) construido con **Rust**, **WebView2** (`tao`/`wry`) y **Ruffle WebAssembly** embebido.

> **Importante:** Este repositorio y sus *releases* **NO incluyen ningún archivo `.swf` ni datos de juegos protegidos por derechos de autor**. Debes añadir tus propios archivos `.swf` obtenidos legalmente en la carpeta `swf/`.

---

## ✨ Características principales

- **Reproductor Flash offline integrado (Ruffle WASM)**
  - Ejecuta los juegos al instante sin instalar plugins ni depender del navegador del sistema.
  - Pantalla completa sin bordes desde el icono pixel-art de la barra de título (salida con `Esc`).
- **Interfaz auténtica Nitrome.com multi-tema y multi-idioma**
  - **23 temas** incluidos: 14 clásicos de `Nitrome.123 (proyecto Ruso)` y 9 temas oficiales de `Nitrome.com (con ventana)`.
  - Combobox de idioma, menú contextual y barra de búsqueda pixel-art generados dinámicamente con *palette-swap* en `<canvas>` según el tema activo.
  - Soporte completo en **Español**, **English** y **Русский**.
- **Ventana Extra — Ripper de Sprites y Música**
  - **Extracción recursiva:** descomprime SWFs anidados dentro de `DefineBinaryData` (tag 87), recuperando sprites y música ocultos en juegos como *Aquanaut*, *Flash Cat*, *Magic Touch*, *Off The Rails* y *Thin Ice*.
  - **Sprites:** vista en lista o grilla, visor grande estilo Windows Photos (zoom, arrastre, navegación con flechas), descarga en formato original o PNG y botón **«Copiar en el portapapeles»**.
  - **Música y audio:** soporte para `MP3`, `WAV`, `ADPCM`, `OGG`, `FLAC`, **Nellymoser / Speex** (decodificados vía `ffmpeg`) y archivos tracker/MIDI (`XM`, `IT`, `S3M`, `MOD`, `MID`).
  - **Reproductor estilo Winamp:** carátula del juego integrada, barra de progreso sincronizada y menú de descarga inteligente (oculta conversiones redundantes al mismo formato original).
  - **Exportador ZIP:** descarga en un clic con nombres y bytes **100% originales** + `cover.png`:
    - **OST (>30s):** solo pistas mayores a 30 segundos + `cover.png`.
    - **Todo original:** todos los audios del SWF intactos + `cover.png`.

---

## 📦 Descarga e instalación (`v1.0.0`)

1. Ve a la pestaña **[Releases](https://github.com/tivp/nitrome-archive-collection/releases/tag/v1.0.0)**.
2. Descarga **`Nitrome-Archive-Collection-v1.0.0-win64-portable.zip`** (recomendado) y extráelo en una carpeta.
3. Coloca tus propios archivos `.swf` dentro de la subcarpeta `swf/` respetando las rutas esperadas por `index.html`.
4. Ejecuta **`Nitrome Archive Collection.exe`**.

> **Opcional (`ffmpeg`):** Si deseas reproducir/convertir audio **Nellymoser / Speex** o transcodificar entre `MP3` y `WAV`, asegúrate de tener `ffmpeg` disponible en tu `PATH`.

---

## 🛠️ Compilar desde el código fuente

Requisitos:
- **Rust** (toolchain MSVC en Windows)
- **WebView2 Runtime** (incluido en Windows 10/11)

```powershell
cargo build --release --manifest-path nitrome-browser/Cargo.toml
```

El ejecutable compilado se generará en:
`nitrome-browser/target/release/nitrome-browser.exe` *(puedes renombrarlo a `Nitrome Archive Collection.exe`)*.

También puedes levantar solo el servidor HTTP local (útil para desarrollo):

```powershell
cargo run --manifest-path nitrome-browser/Cargo.toml -- --serve-only=18080
```

---

## English Summary

**Nitrome Archive Collection** is a Windows desktop launcher and SWF asset archive viewer forked from `Nitrome.123`, powered by **Rust**, **tao/wry (WebView2)**, and embedded **Ruffle WASM**. It features 23 skins (classic + Nitrome.com windowed mode), dynamic pixel-art UI, full `ES`/`EN`/`RU` localization, and a built-in two-pane **Extra** ripper for extracting sprites and audio (including nested SWFs inside `DefineBinaryData`, Nellymoser/Speex decoding via `ffmpeg`, clipboard copy, Winamp-style player with game cover art, and original/OST ZIP export).

**No `.swf` game files are included in this repository or its releases.**

---

## ⚠️ Aviso legal / Disclaimer

Este proyecto es una herramienta independiente de código abierto inspirada en el proyecto comunitario `Nitrome.123`. **No distribuye ni aloja ningún archivo `.swf` ni material de juego propiedad de Nitrome Ltd.** Todos los derechos de los juegos, marcas y gráficos originales pertenecen a sus respectivos propietarios.

## 📄 Licencia

Distribuido bajo la licencia [MIT](LICENSE). Los archivos embebidos de Ruffle en `nitrome-browser/assets/ruffle/` conservan sus licencias originales Apache-2.0 / MIT.
