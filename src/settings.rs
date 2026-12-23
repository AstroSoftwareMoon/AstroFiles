//! User settings, kept as JSON in the user's configuration folder.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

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

/// The colors that items can be marked with, as they are written in a search.
pub const TAGS: [&str; 7] = ["red", "orange", "yellow", "green", "teal", "blue", "purple"];

const MAX_VISITS: usize = 300;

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
    pub folder_sizes: bool,
    /// Remember which folders are used, to offer them first.
    pub remember: bool,
    pub confirm_trash: bool,
    pub restore_tabs: bool,
    pub zoom: f32,
    pub favorites: Vec<PathBuf>,
    /// The color of an item, as a position in `TAGS`.
    pub tags: BTreeMap<PathBuf, u8>,
    /// How often a folder was opened, and when for the last time, in seconds
    /// since 1970.
    pub visits: BTreeMap<PathBuf, (u32, u64)>,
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
            folder_sizes: false,
            remember: true,
            confirm_trash: true,
            restore_tabs: true,
            zoom: 1.0,
            favorites: Vec::new(),
            tags: BTreeMap::new(),
            visits: BTreeMap::new(),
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

    /// Notes that a folder was opened.
    pub fn visit(&mut self, path: &Path) {
        if !self.remember {
            return;
        }
        let entry = self.visits.entry(path.to_path_buf()).or_default();
        *entry = (entry.0.saturating_add(1), now());
        if self.visits.len() > MAX_VISITS {
            let mut ranked = self.frequent();
            ranked.truncate(MAX_VISITS * 3 / 4);
            let keep: std::collections::HashSet<PathBuf> = ranked.into_iter().map(|r| r.0).collect();
            self.visits.retain(|path, _| keep.contains(path));
        }
    }

    /// The folders with how much they are used, the most used first. A visit
    /// counts less the longer ago it is.
    pub fn frequent(&self) -> Vec<(PathBuf, f32)> {
        let now = now();
        let mut out: Vec<(PathBuf, f32)> = self
            .visits
            .iter()
            .map(|(path, (count, last))| {
                let days = now.saturating_sub(*last) as f32 / 86400.0;
                (path.clone(), (*count).min(1000) as f32 / (1.0 + days / 3.0))
            })
            .collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out
    }

    /// Lets the marks of items follow them to their new place.
    pub fn follow(&mut self, moves: &[(PathBuf, PathBuf)]) {
        if self.tags.is_empty() {
            return;
        }
        let mut moved = Vec::new();
        for (new, old) in moves {
            let inside: Vec<PathBuf> = self.tags.keys().filter(|k| k.starts_with(old)).cloned().collect();
            for path in inside {
                let Some(tag) = self.tags.remove(&path) else { continue };
                let rest = path.strip_prefix(old).unwrap_or(Path::new(""));
                // Joining an empty path would add a separator at the end.
                let target = if rest.as_os_str().is_empty() { new.clone() } else { new.join(rest) };
                moved.push((target, tag));
            }
        }
        self.tags.extend(moved);
    }

    /// Forgets everything. Other files in the folder stay.
    pub fn delete() {
        let Some(file) = file() else { return };
        let _ = fs::remove_file(&file);
        if let Some(dir) = file.parent() {
            let _ = fs::remove_dir(dir);
        }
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

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn used_folders_come_first() {
        let mut s = Settings::default();
        for _ in 0..3 {
            s.visit(Path::new("often"));
        }
        s.visit(Path::new("once"));
        s.visits.insert("long ago".into(), (20, now() - 60 * 86400));
        let order: Vec<_> = s.frequent().into_iter().map(|f| f.0).collect();
        assert_eq!(order, ["often", "once", "long ago"].map(PathBuf::from));
        for n in 0..1000 {
            s.visit(Path::new(&format!("f{n}")));
        }
        assert!(s.visits.len() <= MAX_VISITS);
        s.remember = false;
        s.visit(Path::new("secret"));
        assert!(!s.visits.contains_key(Path::new("secret")));
    }

    #[test]
    fn marks_follow_their_items() {
        let mut s = Settings::default();
        s.tags.insert("a/b".into(), 1);
        s.tags.insert("a/b/c".into(), 2);
        s.tags.insert("a/bc".into(), 3);
        s.follow(&[("x".into(), "a/b".into())]);
        let tags: Vec<_> = s.tags.into_iter().collect();
        assert_eq!(tags, [("a/bc".into(), 3), ("x".into(), 1), ("x/c".into(), 2)]);
        // Two that swap their names.
        let mut s = Settings::default();
        s.tags.insert("a".into(), 1);
        s.tags.insert("b".into(), 2);
        s.follow(&[("b".into(), "a".into()), ("a".into(), "b".into())]);
        assert_eq!(s.tags.into_iter().collect::<Vec<_>>(), [("a".into(), 2), ("b".into(), 1)]);
    }

    #[test]
    fn unknown_and_missing_fields_are_fine() {
        let s: Settings = serde_json::from_str(r#"{"zoom":1.5,"from_the_future":1}"#).unwrap();
        assert_eq!(s.zoom, 1.5);
        assert!(s.confirm_trash);
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap().zoom, 1.5);
    }
}
