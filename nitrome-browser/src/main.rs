#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod ripper;
mod server;

use std::path::{Path, PathBuf};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Fullscreen, Icon, WindowBuilder};
use wry::{NewWindowResponse, WebViewBuilder};

const WINDOW_ICON_RGBA: &[u8] = include_bytes!("../assets/nitrome_64.rgba");
const WINDOW_ICON_BLUE_RGBA: &[u8] = include_bytes!("../assets/nitrome_64_blue.rgba");

enum UserEvent {
    SetFullscreen(bool),
    SetOnlineIcon(bool),
}

fn is_nitrome_root(dir: &Path) -> bool {
    dir.join("index.html").is_file() && dir.join("swf").is_dir()
}

fn find_site_root(cli_path: Option<&str>) -> Result<(PathBuf, String), String> {
    if let Some(raw) = cli_path {
        let p = PathBuf::from(raw);
        if p.is_file() {
            let parent = p
                .parent()
                .ok_or_else(|| "No se pudo determinar la carpeta del archivo HTML".to_string())?
                .to_path_buf();
            let file = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("index.html")
                .to_string();
            return Ok((parent, file));
        }
        if p.is_dir() {
            return Ok((p, "index.html".to_string()));
        }
        return Err(format!("La ruta indicada no existe: {raw}"));
    }

    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors().skip(1).take(5) {
            if is_nitrome_root(ancestor) {
                return Ok((ancestor.to_path_buf(), "index.html".to_string()));
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors().take(5) {
            if is_nitrome_root(ancestor) {
                return Ok((ancestor.to_path_buf(), "index.html".to_string()));
            }
        }
    }

    Err("No se encontró la carpeta del sitio Nitrome.123 (index.html + swf/). Coloca este ejecutable dentro de la carpeta o pásale la ruta como argumento.".to_string())
}

fn parse_args() -> (Option<String>, Option<u16>) {
    let mut path_arg = None;
    let mut serve_only_port = None;

    for arg in std::env::args().skip(1) {
        if arg == "--serve-only" {
            serve_only_port = Some(0);
        } else if let Some(val) = arg.strip_prefix("--serve-only=") {
            serve_only_port = Some(val.parse::<u16>().unwrap_or(0));
        } else if !arg.starts_with("--") && path_arg.is_none() {
            path_arg = Some(arg);
        }
    }

    (path_arg, serve_only_port)
}

fn main() {
    let (path_arg, serve_only_port) = parse_args();
    let (site_root, entry_file) = match find_site_root(path_arg.as_deref()) {
        Ok(res) => res,
        Err(msg) => {
            eprintln!("Error: {msg}");
            std::process::exit(1);
        }
    };

    let preferred_port = serve_only_port.unwrap_or(0);
    let embedded = match server::EmbeddedServer::start(site_root, preferred_port) {
        Ok(s) => s,
        Err(msg) => {
            eprintln!("Error: {msg}");
            std::process::exit(1);
        }
    };

    let url = format!("http://127.0.0.1:{}/{entry_file}", embedded.port);

    if serve_only_port.is_some() {
        println!("Nitrome browser server listening at {url}");
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window_icon_pink = Icon::from_rgba(WINDOW_ICON_RGBA.to_vec(), 64, 64).ok();
    let window_icon_blue = Icon::from_rgba(WINDOW_ICON_BLUE_RGBA.to_vec(), 64, 64).ok();

    let window = WindowBuilder::new()
        .with_title("Nitrome Archive Collection")
        .with_inner_size(LogicalSize::new(1120.0, 760.0))
        .with_window_icon(window_icon_pink.clone())
        .build(&event_loop)
        .expect("No se pudo crear la ventana");

    let _webview = WebViewBuilder::new()
        .with_url(&url)
        .with_autoplay(true)
        .with_new_window_req_handler(|_url, _features| NewWindowResponse::Deny)
        .with_download_started_handler(|_url, dest| {
            let suggested = dest
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("archivo")
                .to_string();
            let chosen = rfd::FileDialog::new()
                .set_file_name(&suggested)
                .save_file();
            match chosen {
                Some(path) => {
                    *dest = path;
                    true
                }
                None => false,
            }
        })
        .with_ipc_handler(move |req| match req.body().as_str() {
            "fullscreen:on" => {
                let _ = proxy.send_event(UserEvent::SetFullscreen(true));
            }
            "fullscreen:off" => {
                let _ = proxy.send_event(UserEvent::SetFullscreen(false));
            }
            "icon:online" => {
                let _ = proxy.send_event(UserEvent::SetOnlineIcon(true));
            }
            "icon:local" => {
                let _ = proxy.send_event(UserEvent::SetOnlineIcon(false));
            }
            _ => {}
        })
        .build(&window)
        .expect("No se pudo inicializar WebView2");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::SetFullscreen(enable)) => {
                if enable {
                    window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                } else {
                    window.set_fullscreen(None);
                }
            }
            Event::UserEvent(UserEvent::SetOnlineIcon(online)) => {
                if online {
                    window.set_window_icon(window_icon_blue.clone());
                } else {
                    window.set_window_icon(window_icon_pink.clone());
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
