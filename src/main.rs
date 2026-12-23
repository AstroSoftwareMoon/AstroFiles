#![windows_subsystem = "windows"]

use std::path::PathBuf;

use astrofiles::settings::Settings;
use astrofiles::ui::{App, decode};
use eframe::egui::{IconData, ViewportBuilder};

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    // The process starts itself again with this if OpenGL doesn't work.
    let fallback = args.first().is_some_and(|a| a == "--direct3d");
    let open: Vec<PathBuf> = args
        .iter()
        .filter(|a| !a.starts_with("--"))
        .map(|a| PathBuf::from(a.trim_matches('"')))
        .filter(|p| p.is_dir())
        .collect();
    if let Err(error) = run(open, fallback) {
        if !fallback && cfg!(windows) && restart(&args) {
            return;
        }
        let _ = std::fs::write(std::env::temp_dir().join("AstroFiles-error.log"), error.to_string());
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn restart(args: &[String]) -> bool {
    std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--direct3d").args(args).spawn()).is_ok()
}

fn run(open: Vec<PathBuf>, _direct3d: bool) -> eframe::Result {
    let settings = Settings::load();
    let icon = decode(include_bytes!("../assets/logo.png"));
    let icon = IconData {
        width: icon.width() as u32,
        height: icon.height() as u32,
        rgba: icon.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect(),
    };
    let viewport = ViewportBuilder::default()
        .with_title("AstroFiles")
        .with_app_id("AstroFiles")
        .with_icon(icon)
        .with_decorations(false)
        .with_inner_size(settings.window)
        .with_min_inner_size([560.0, 400.0])
        .with_maximized(settings.maximized);
    let options = eframe::NativeOptions {
        viewport,
        renderer: {
            #[cfg(windows)]
            if _direct3d {
                eframe::Renderer::Wgpu
            } else {
                eframe::Renderer::Glow
            }
            #[cfg(not(windows))]
            eframe::Renderer::Glow
        },
        persist_window: false,
        centered: true,
        clipboard_shortcuts: false,
        ..Default::default()
    };
    eframe::run_native("AstroFiles", options, Box::new(|cc| Ok(Box::new(App::new(cc, settings, open)))))
}
