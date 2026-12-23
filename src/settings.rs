//! User settings, kept as JSON in the user's configuration folder.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::Sort;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum View {
    List,
    Grid,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `None` follows the system.
    pub language: Option<String>,
    pub theme: Theme,
    pub accent: usize,
    pub view: View,
    pub grid_size: f32,
    pub sort: Sort,
    pub show_hidden: bool,
    pub show_details: bool,
    pub confirm_trash: bool,
    pub restore_tabs: bool,
    pub zoom: f32,
    pub favorites: Vec<PathBuf>,
    pub tabs: Vec<PathBuf>,
    pub window: [f32; 2],
    pub maximized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: None,
            theme: Theme::System,
            accent: 0,
            view: View::List,
            grid_size: 128.0,
            sort: Sort::default(),
            show_hidden: false,
            show_details: true,
            confirm_trash: true,
            restore_tabs: true,
            zoom: 1.0,
            favorites: Vec::new(),
            tabs: Vec::new(),
            window: [1280.0, 800.0],
            maximized: false,
        }
    }
}

fn file() -> Option<PathBuf> {
    // For a portable copy, and for tests.
    if let Some(dir) = std::env::var_os("ASTROFILES_CONFIG") {
        return Some(PathBuf::from(dir).join("settings.json"));
    }
    Some(dirs::config_dir()?.join("AstroFiles").join("settings.json"))
}

impl Settings {
    /// A missing or damaged file gives the defaults.
    pub fn load() -> Settings {
        let text = file().and_then(|f| fs::read_to_string(f).ok());
        let mut s: Settings = text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        s.zoom = if s.zoom.is_finite() { s.zoom.clamp(0.6, 2.5) } else { 1.0 };
        s.grid_size = if s.grid_size.is_finite() { s.grid_size.clamp(80.0, 256.0) } else { 128.0 };
        s
    }

    pub fn save(&self) {
        let Some(file) = file() else { return };
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let temp = file.with_extension("tmp");
        let _ = fs::create_dir_all(file.parent().unwrap_or(&file));
        if fs::write(&temp, text).is_ok() {
            let _ = fs::rename(&temp, &file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_and_missing_fields_are_fine() {
        let s: Settings = serde_json::from_str(r#"{"zoom":1.5,"from_the_future":1}"#).unwrap();
        assert_eq!(s.zoom, 1.5);
        assert!(s.confirm_trash);
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap().zoom, 1.5);
    }
}
