#![windows_subsystem = "windows"]

use std::path::PathBuf;

use astrofiles::settings::Settings;
use astrofiles::setup;
use astrofiles::ui::{App, Setup, decode};
use eframe::egui::{IconData, ViewportBuilder};

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    // The process starts itself again with this if OpenGL doesn't work.
    let fallback = args.first().is_some_and(|a| a == "--direct3d");
    let removing = args.iter().any(|a| a == "--uninstall");
    let installing = !removing && setup::wants_install(&args);
    if (removing || installing) && args.iter().any(|a| a == "--silent") {
        silent(removing, &args);
    }
    let result = if removing || installing { run_setup(removing, fallback) } else { run(folders(&args), fallback) };
    if let Err(error) = result {
        if !fallback && cfg!(windows) && restart(&args) {
            return;
        }
        let _ = std::fs::write(std::env::temp_dir().join("AstroFiles-error.log"), error.to_string());
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn folders(args: &[String]) -> Vec<PathBuf> {
    args.iter()
        .filter(|a| !a.starts_with("--"))
        .map(|a| a.trim_matches('"'))
        // Windows passes `"C:\"`, where the end counts as an escaped quote.
        .map(|a| if a.len() == 2 && a.ends_with(':') { PathBuf::from(format!("{a}\\")) } else { PathBuf::from(a) })
        .filter(|p| p.is_dir())
        .collect()
}

/// Installs or removes without a window, for scripts. The desktop's shortcut
/// has to be asked for.
fn silent(removing: bool, args: &[String]) -> ! {
    let result = if removing {
        setup::uninstall(args.iter().any(|a| a == "--delete-settings"))
    } else {
        astrofiles::i18n::set_language(Settings::load().language.as_deref());
        let options = setup::Options {
            desktop: args.iter().any(|a| a == "--desktop"),
            menu: !args.iter().any(|a| a == "--no-menu"),
            menu_text: astrofiles::i18n::t("setup.open_in"),
        };
        setup::install(options).map(drop)
    };
    if let Err(error) = &result {
        eprintln!("{error}");
    }
    std::process::exit(i32::from(result.is_err()))
}

fn restart(args: &[String]) -> bool {
    std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg("--direct3d").args(args).spawn()).is_ok()
}

fn renderer(_direct3d: bool) -> eframe::Renderer {
    #[cfg(windows)]
    if _direct3d {
        return eframe::Renderer::Wgpu;
    }
    eframe::Renderer::Glow
}

fn icon() -> IconData {
    let icon = decode(include_bytes!("../assets/logo.png"));
    IconData {
        width: icon.width() as u32,
        height: icon.height() as u32,
        rgba: icon.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect(),
    }
}

fn run_setup(removing: bool, direct3d: bool) -> eframe::Result {
    let settings = Settings::load();
    let viewport = ViewportBuilder::default()
        .with_title("AstroFiles")
        .with_app_id("AstroFiles")
        .with_icon(icon())
        .with_inner_size(astrofiles::ui::SETUP_SIZE)
        .with_resizable(false)
        .with_maximize_button(false);
    let options = eframe::NativeOptions {
        viewport,
        renderer: renderer(direct3d),
        persist_window: false,
        centered: true,
        ..Default::default()
    };
    let language = settings.language;
    eframe::run_native(
        "AstroFiles Setup",
        options,
        Box::new(move |cc| Ok(Box::new(Setup::new(cc, language.as_deref(), removing)))),
    )
}

fn run(open: Vec<PathBuf>, direct3d: bool) -> eframe::Result {
    std::thread::spawn(setup::after_start);
    let settings = Settings::load();
    let viewport = ViewportBuilder::default()
        .with_title("AstroFiles")
        .with_app_id("AstroFiles")
        .with_icon(icon())
        .with_decorations(false)
        .with_inner_size(settings.window)
        .with_min_inner_size([560.0, 400.0])
        .with_maximized(settings.maximized);
    let options = eframe::NativeOptions {
        viewport,
        renderer: renderer(direct3d),
        persist_window: false,
        centered: true,
        clipboard_shortcuts: false,
        ..Default::default()
    };
    eframe::run_native("AstroFiles", options, Box::new(|cc| Ok(Box::new(App::new(cc, settings, open)))))
}
