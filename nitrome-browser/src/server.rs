use crate::ripper;
use std::collections::HashMap;
use std::fs::File;
use std::io::Cursor;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::thread;
use tiny_http::{Header, Request, Response, Server, StatusCode};

const RUFFLE_JS: &[u8] = include_bytes!("../assets/ruffle/ruffle.js");
const RUFFLE_WASM_MAIN: &[u8] = include_bytes!("../assets/ruffle/ruffle_web_bg.QDRSAAAZ.wasm");
const RUFFLE_WASM_MVP: &[u8] = include_bytes!("../assets/ruffle/ruffle_web-wasm_mvp_bg.UMWKJ7EM.wasm");

const WORKER_THREADS: usize = 8;

pub struct EmbeddedServer {
    pub port: u16,
    server: Arc<Server>,
}

impl EmbeddedServer {
    pub fn start(site_root: PathBuf, preferred_port: u16) -> Result<Self, String> {
        let addr = format!("127.0.0.1:{preferred_port}");
        let server = Server::http(&addr)
            .map_err(|e| format!("No se pudo iniciar el servidor local en {addr}: {e}"))?;
        let port = server
            .server_addr()
            .to_ip()
            .ok_or_else(|| "No se pudo obtener la dirección IP del servidor".to_string())?
            .port();
        let server = Arc::new(server);
        let root = Arc::new(site_root);

        for i in 0..WORKER_THREADS {
            let srv = Arc::clone(&server);
            let rt = Arc::clone(&root);
            thread::Builder::new()
                .name(format!("nitrome-http-{i}"))
                .spawn(move || {
                    for request in srv.incoming_requests() {
                        handle_request(request, &rt);
                    }
                })
                .map_err(|e| format!("No se pudo iniciar el hilo HTTP {i}: {e}"))?;
        }

        Ok(Self { port, server })
    }

    pub fn shutdown(&self) {
        self.server.unblock();
    }
}

impl Drop for EmbeddedServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("header válido")
}

fn header_value(req: &Request, name: &'static str) -> String {
    req.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str().trim().to_ascii_lowercase())
        .unwrap_or_default()
}

fn split_url(url: &str) -> (&str, &str) {
    let without_hash = url.split('#').next().unwrap_or(url);
    match without_hash.split_once('?') {
        Some((p, q)) => (p, q),
        None => (without_hash, ""),
    }
}

fn parse_query(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn resolve_safe_path(root: &Path, decoded_path: &str) -> Option<PathBuf> {
    let rel = decoded_path.trim_start_matches('/');
    let mut candidate = root.to_path_buf();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(part) => candidate.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(candidate)
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("swf") => "application/x-shockwave-flash",
        Some("wasm") => "application/wasm",
        Some("xml") => "application/xml; charset=utf-8",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("eot") => "application/vnd.ms-fontobject",
        Some("json") => "application/json; charset=utf-8",
        Some("pkg") | Some("dat") => "application/octet-stream",
        _ => "application/octet-stream",
    }
}

fn js_string_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '<' => out.push_str("\\u003C"),
            '>' => out.push_str("\\u003E"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn ruffle_player_html(raw_url: &str, base_dir: &str) -> String {
    let url_lit = js_string_literal(raw_url);
    let base_lit = js_string_literal(base_dir);
    format!(
        r#"<!DOCTYPE html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Ruffle</title>
<style>
html, body {{
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #000;
}}
ruffle-player {{
    display: block;
    width: 100%;
    height: 100%;
}}
</style>
<script>
window.RufflePlayer = window.RufflePlayer || {{}};
window.RufflePlayer.config = {{
    publicPath: "/__ruffle__/",
    autoplay: "on",
    unmuteOverlay: "hidden",
    splashScreen: false,
    letterbox: "on",
    quality: "high",
    contextMenu: "on",
    openUrlMode: "deny",
    maxExecutionDuration: 30,
    favorFlash: false
}};
</script>
<script src="/__ruffle__/ruffle.js"></script>
</head>
<body>
<script>
window.addEventListener("keydown", function (e) {{
    if (e.key === "Escape") {{
        window.parent.postMessage("nitrome:exit-fullscreen", "*");
    }}
}}, true);
window.addEventListener("DOMContentLoaded", function () {{
    var ruffle = window.RufflePlayer.newest();
    var player = ruffle.createPlayer();
    document.body.appendChild(player);
    player.load({{
        url: {url_lit},
        base: {base_lit}
    }}).then(function () {{
        player.focus();
    }}).catch(function (err) {{
        console.error("Error al ejecutar SWF:", err);
        var box = document.createElement("div");
        box.style.cssText = "position:fixed;inset:0;display:flex;align-items:center;justify-content:center;padding:24px;box-sizing:border-box;background:#101820;color:#fff;font-family:'Segoe UI',Arial,sans-serif;text-align:center;line-height:1.5;font-size:13px;";
        var msg = String((err && err.message) || err || "Error al cargar SWF remoto");
        box.innerHTML = "<div><div style='color:#59acff;font-weight:700;font-size:15px;margin-bottom:8px;'>No se pudo cargar el SWF online</div><div style='color:#cfd8e3;max-width:460px;word-break:break-word;'>" + msg.replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;") + "</div></div>";
        document.body.appendChild(box);
    }});
}});
</script>
</body>
</html>
"#
    )
}

fn respond_bytes(req: Request, bytes: &'static [u8], content_type: &str, cache: &str) {
    let len = bytes.len();
    let resp = Response::new(
        StatusCode(200),
        vec![
            header("Content-Type", content_type),
            header("Cache-Control", cache),
        ],
        Cursor::new(bytes),
        Some(len),
        None,
    );
    let _ = req.respond(resp);
}

fn respond_vec(
    req: Request,
    bytes: Vec<u8>,
    content_type: &str,
    download_filename: Option<&str>,
    support_ranges: bool,
) {
    let total = bytes.len();
    let mut headers = vec![
        header("Content-Type", content_type),
        header("Cache-Control", "no-cache"),
    ];
    if let Some(fname) = download_filename {
        headers.push(header(
            "Content-Disposition",
            &format!("attachment; filename=\"{fname}\""),
        ));
    }

    if support_ranges && download_filename.is_none() {
        headers.push(header("Accept-Ranges", "bytes"));
        let range_hdr = header_value(&req, "Range");
        if let Some(spec) = range_hdr.strip_prefix("bytes=") {
            if let Some((start_s, end_s)) = spec.split_once('-') {
                let start = start_s.trim().parse::<usize>().ok();
                let end = if end_s.trim().is_empty() {
                    Some(total.saturating_sub(1))
                } else {
                    end_s.trim().parse::<usize>().ok()
                };
                if let (Some(s), Some(e)) = (start, end) {
                    if s < total && s <= e {
                        let e_clamped = e.min(total.saturating_sub(1));
                        let slice = bytes[s..=e_clamped].to_vec();
                        let len = slice.len();
                        headers.push(header(
                            "Content-Range",
                            &format!("bytes {s}-{e_clamped}/{total}"),
                        ));
                        let resp = Response::new(
                            StatusCode(206),
                            headers,
                            Cursor::new(slice),
                            Some(len),
                            None,
                        );
                        let _ = req.respond(resp);
                        return;
                    }
                }
            }
        }
    }

    let resp = Response::new(StatusCode(200), headers, Cursor::new(bytes), Some(total), None);
    let _ = req.respond(resp);
}

fn respond_string(req: Request, status: u16, body: String, content_type: &str) {
    let resp = Response::from_string(body)
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", content_type))
        .with_header(header("Cache-Control", "no-cache"));
    let _ = req.respond(resp);
}

fn handle_ripped_api(req: Request, path: &str, query: &str, site_root: &Path) {
    let params = parse_query(query);
    let Some(game_rel) = params.get("game") else {
        respond_string(
            req,
            400,
            r#"{"error":"Falta parámetro game"}"#.to_string(),
            "application/json; charset=utf-8",
        );
        return;
    };

    let extracted = match ripper::extract_game(site_root, game_rel) {
        Ok(g) => g,
        Err(msg) => {
            let err_json = serde_json::json!({ "error": msg }).to_string();
            respond_string(req, 404, err_json, "application/json; charset=utf-8");
            return;
        }
    };

    match path {
        "/__api__/ripped/list" => {
            let json = serde_json::to_string(&extracted.to_meta())
                .unwrap_or_else(|_| r#"{"error":"Error serializando JSON"}"#.to_string());
            respond_string(req, 200, json, "application/json; charset=utf-8");
        }
        "/__api__/ripped/image" => {
            let id = params
                .get("id")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            let fmt = params.get("fmt").map(|s| s.as_str()).unwrap_or("png");
            let download = params.get("download").map(|s| s == "1").unwrap_or(false);

            let Some(sprite) = extracted.sprites.iter().find(|s| s.id == id) else {
                respond_string(req, 404, "Sprite no encontrado".to_string(), "text/plain; charset=utf-8");
                return;
            };

            let (bytes, mime, filename) = if fmt == "original" {
                (
                    sprite.orig_bytes.clone(),
                    sprite.orig_mime,
                    format!("{}.{}", sprite.name, sprite.orig_ext),
                )
            } else {
                (sprite.png_bytes.clone(), "image/png", format!("{}.png", sprite.name))
            };
            let dl_name = if download { Some(filename.as_str()) } else { None };
            respond_vec(req, bytes, mime, dl_name, false);
        }
        "/__api__/ripped/audio" => {
            let id = params
                .get("id")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            let fmt = params.get("fmt").map(|s| s.as_str()).unwrap_or("play");
            let download = params.get("download").map(|s| s == "1").unwrap_or(false);

            let Some(sound) = extracted.sounds.iter().find(|s| s.id == id) else {
                respond_string(req, 404, "Sonido no encontrado".to_string(), "text/plain; charset=utf-8");
                return;
            };

            match ripper::convert_audio(sound, fmt) {
                Ok((bytes, mime, filename)) => {
                    let dl_name = if download { Some(filename.as_str()) } else { None };
                    respond_vec(req, bytes, mime, dl_name, true);
                }
                Err(msg) => {
                    respond_string(req, 500, msg, "text/plain; charset=utf-8");
                }
            }
        }
        "/__api__/ripped/audio-zip" => {
            let min_sec = params
                .get("min_sec")
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0)
                .max(0.0);
            match ripper::build_audio_zip(site_root, &extracted, min_sec) {
                Ok((bytes, filename)) => {
                    respond_vec(req, bytes, "application/zip", Some(&filename), false);
                }
                Err(msg) => {
                    respond_string(req, 404, msg, "text/plain; charset=utf-8");
                }
            }
        }
        "/__api__/ripped/sprites-zip" => {
            let fmt = params.get("fmt").map(|s| s.as_str()).unwrap_or("original");
            match ripper::build_sprites_zip(&extracted, fmt) {
                Ok((bytes, filename)) => {
                    respond_vec(req, bytes, "application/zip", Some(&filename), false);
                }
                Err(msg) => {
                    respond_string(req, 404, msg, "text/plain; charset=utf-8");
                }
            }
        }
        _ => {
            respond_string(req, 404, "Endpoint desconocido".to_string(), "text/plain; charset=utf-8");
        }
    }
}

fn handle_request(req: Request, site_root: &Path) {
    let (raw_path, query) = split_url(req.url());
    let normalized_path = if raw_path == "/" {
        "/index.html"
    } else {
        raw_path
    };

    // Assets de Ruffle embebidos dentro del binario Rust.
    match normalized_path {
        "/__ruffle__/ruffle.js" => {
            respond_bytes(
                req,
                RUFFLE_JS,
                "application/javascript; charset=utf-8",
                "public, max-age=31536000, immutable",
            );
            return;
        }
        "/__ruffle__/ruffle_web_bg.QDRSAAAZ.wasm" => {
            respond_bytes(
                req,
                RUFFLE_WASM_MAIN,
                "application/wasm",
                "public, max-age=31536000, immutable",
            );
            return;
        }
        "/__ruffle__/ruffle_web-wasm_mvp_bg.UMWKJ7EM.wasm" => {
            respond_bytes(
                req,
                RUFFLE_WASM_MVP,
                "application/wasm",
                "public, max-age=31536000, immutable",
            );
            return;
        }
        "/__player__" => {
            let params = parse_query(query);
            let Some(remote_url) = params.get("url").map(|s| s.trim()) else {
                respond_string(req, 400, "Falta parámetro url".to_string(), "text/plain; charset=utf-8");
                return;
            };
            if !(remote_url.starts_with("http://") || remote_url.starts_with("https://")) {
                respond_string(req, 400, "URL inválida".to_string(), "text/plain; charset=utf-8");
                return;
            }
            let base_dir = match remote_url.rfind('/') {
                Some(idx) => &remote_url[..=idx],
                None => remote_url,
            };
            let html = ruffle_player_html(remote_url, base_dir);
            respond_string(req, 200, html, "text/html; charset=utf-8");
            return;
        }
        p if p.starts_with("/__api__/ripped/") => {
            let owned_path = p.to_string();
            let owned_query = query.to_string();
            handle_ripped_api(req, &owned_path, &owned_query, site_root);
            return;
        }
        _ => {}
    }

    let decoded = percent_decode(normalized_path);
    let Some(file_path) = resolve_safe_path(site_root, &decoded) else {
        respond_string(req, 403, "Acceso denegado".to_string(), "text/plain; charset=utf-8");
        return;
    };

    if !file_path.is_file() {
        respond_string(req, 404, "No encontrado".to_string(), "text/plain; charset=utf-8");
        return;
    }

    // Interceptar navegación a archivos .swf para ejecutarlos inmediatamente con Ruffle embebido.
    let is_swf = file_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("swf"));

    if is_swf {
        let is_raw = query.split('&').any(|part| part == "raw=1");
        let sec_fetch_dest = header_value(&req, "Sec-Fetch-Dest");
        let accept = header_value(&req, "Accept");
        let is_navigation = !is_raw
            && (sec_fetch_dest == "iframe"
                || sec_fetch_dest == "document"
                || (sec_fetch_dest.is_empty() && accept.contains("text/html")));

        if is_navigation {
            let base_dir = match normalized_path.rfind('/') {
                Some(idx) => &normalized_path[..=idx],
                None => "/",
            };
            let raw_url = format!("{normalized_path}?raw=1");
            let html = ruffle_player_html(&raw_url, base_dir);
            respond_string(req, 200, html, "text/html; charset=utf-8");
            return;
        }
    }

    match File::open(&file_path) {
        Ok(file) => {
            let ct = content_type_for(&file_path);
            let mut resp = Response::from_file(file).with_header(header("Content-Type", ct));
            if matches!(
                file_path.extension().and_then(|e| e.to_str()),
                Some("html") | Some("htm") | Some("js") | Some("css")
            ) {
                resp = resp.with_header(header("Cache-Control", "no-cache"));
            }
            let _ = req.respond(resp);
        }
        Err(_) => {
            respond_string(
                req,
                500,
                "Error al leer el archivo".to_string(),
                "text/plain; charset=utf-8",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    fn http_get(port: u16, path: &str, extra_headers: &[(&str, &str)]) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("conectar");
        let mut req = format!("GET {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
        for (k, v) in extra_headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).expect("escribir");

        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).expect("leer");
        let split = buf
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("fin headers");
        let headers = String::from_utf8_lossy(&buf[..split]).into_owned();
        let body = buf[split + 4..].to_vec();
        (headers, body)
    }

    #[test]
    fn serves_clean_html_embedded_ruffle_and_intercepts_swf() {
        let site_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("carpeta padre")
            .to_path_buf();
        let srv = EmbeddedServer::start(site_root, 0).expect("iniciar servidor");

        // 1. index.html limpio en español sin ruffle.js
        let (h, b) = http_get(srv.port, "/index.html", &[]);
        let body = String::from_utf8_lossy(&b);
        assert!(h.contains("200 OK"), "headers: {h}");
        assert!(h.to_ascii_lowercase().contains("text/html"), "headers: {h}");
        assert!(body.contains("¿El juego no funciona?"));
        assert!(!body.contains("ruffle.js"));

        // 2. Ruffle JS embebido
        let (h, b) = http_get(srv.port, "/__ruffle__/ruffle.js", &[]);
        assert!(h.contains("200 OK"), "headers: {h}");
        assert!(h.to_ascii_lowercase().contains("application/javascript"), "headers: {h}");
        assert!(!b.is_empty());

        // 3. Ruffle WASM embebido
        let (h, b) = http_get(srv.port, "/__ruffle__/ruffle_web_bg.QDRSAAAZ.wasm", &[]);
        assert!(h.contains("200 OK"), "headers: {h}");
        assert!(h.to_ascii_lowercase().contains("application/wasm"), "headers: {h}");
        assert!(
            b.starts_with(b"\0asm"),
            "wasm headers: {h}\nfirst bytes: {:?}",
            &b[..b.len().min(16)]
        );

        // 4. Navegación iframe a SWF -> devuelve wrapper Ruffle
        let (h, b) = http_get(
            srv.port,
            "/swf/badicecream/badicecream.swf",
            &[("Sec-Fetch-Dest", "iframe")],
        );
        let wrapper = String::from_utf8_lossy(&b);
        assert!(h.contains("200 OK"), "headers: {h}");
        assert!(h.to_ascii_lowercase().contains("text/html"), "headers: {h}");
        assert!(wrapper.contains("\"/swf/badicecream/badicecream.swf?raw=1\""));
        assert!(wrapper.contains("base: \"/swf/badicecream/\""));
        assert!(wrapper.contains("openUrlMode: \"deny\""));
        assert!(!wrapper.contains("openUrlMode: \"confirm\""));
        assert!(wrapper.contains("nitrome:exit-fullscreen"));

        // 5. Petición ?raw=1 -> devuelve el binario SWF
        let (h, b) = http_get(srv.port, "/swf/badicecream/badicecream.swf?raw=1", &[]);
        assert!(h.contains("200 OK"), "headers: {h}");
        assert!(
            h.to_ascii_lowercase().contains("application/x-shockwave-flash"),
            "headers: {h}"
        );
        assert!(
            b.starts_with(b"FWS") || b.starts_with(b"CWS") || b.starts_with(b"ZWS"),
            "cabecera SWF inválida"
        );

        // 6. Recurso relativo del juego (.pkg)
        let (h, b) = http_get(srv.port, "/swf/badicecream/NitromeAPI.pkg", &[]);
        assert!(h.contains("200 OK"), "headers: {h}");
        assert!(!b.is_empty());

        // 7. Bloqueo de path traversal
        let (h, _) = http_get(srv.port, "/../secret.txt", &[]);
        assert!(h.contains("403"), "headers: {h}");
    }

    #[test]
    fn ripped_api_extracts_sprites_and_audio_with_range_and_conversion() {
        let site_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("carpeta padre")
            .to_path_buf();
        let srv = EmbeddedServer::start(site_root, 0).expect("iniciar servidor");

        let (h, b) = http_get(srv.port, "/__api__/ripped/list?game=avalanche/avalanche.swf", &[]);
        assert!(h.contains("200 OK"), "headers: {h}");
        let meta: serde_json::Value = serde_json::from_slice(&b).expect("json válido");
        let sprites = meta["sprites"].as_array().expect("sprites array");
        let sounds = meta["sounds"].as_array().expect("sounds array");
        assert!(!sprites.is_empty(), "avalanche debería tener sprites");
        assert!(!sounds.is_empty(), "avalanche debería tener sonidos");

        // Descargar primer sprite como PNG
        let sid = sprites[0]["id"].as_u64().expect("sprite id");
        let (h, png) = http_get(
            srv.port,
            &format!("/__api__/ripped/image?game=avalanche/avalanche.swf&id={sid}&fmt=png"),
            &[],
        );
        assert!(h.contains("200 OK"), "headers: {h}");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "PNG inválido");

        // Primer sonido reproducible: Range 206 + WAV + MP3
        let snd_id = sounds
            .iter()
            .find(|s| s["playable"].as_bool() == Some(true))
            .expect("al menos 1 sonido reproducible")["id"]
            .as_u64()
            .expect("sound id");

        let (h, part) = http_get(
            srv.port,
            &format!("/__api__/ripped/audio?game=avalanche/avalanche.swf&id={snd_id}&fmt=play"),
            &[("Range", "bytes=0-63")],
        );
        assert!(h.contains("206"), "esperado 206 Partial Content, got: {h}");
        assert_eq!(part.len(), 64);

        let (h, wav) = http_get(
            srv.port,
            &format!("/__api__/ripped/audio?game=avalanche/avalanche.swf&id={snd_id}&fmt=wav&download=1"),
            &[],
        );
        assert!(h.contains("200 OK"), "wav headers: {h}");
        assert!(wav.starts_with(b"RIFF") && &wav[8..12] == b"WAVE", "WAV inválido");

        let (h, mp3) = http_get(
            srv.port,
            &format!("/__api__/ripped/audio?game=avalanche/avalanche.swf&id={snd_id}&fmt=mp3&download=1"),
            &[],
        );
        assert!(h.contains("200 OK"), "mp3 headers: {h}");
        assert!(!mp3.is_empty());
    }
}
