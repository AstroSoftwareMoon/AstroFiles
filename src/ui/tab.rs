//! One tab: where it is, what it shows and what's selected.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use trash::TrashItem;

use crate::analyze::{Duplicates, FolderSizes, Node, Task};
use crate::compare::Comparison;
use crate::model::{Entry, Sort, sort_entries};
use crate::search::{Query, Search};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Folder,
    Usage,
    Duplicates,
    /// This folder and `Tab::other`, side by side.
    Compare,
    RecycleBin,
}

pub enum Work<T> {
    Running(Task<T>),
    Done(T),
}

impl<T: Send + 'static> Work<T> {
    pub fn poll(&mut self) -> bool {
        if let Work::Running(task) = self
            && let Some(result) = task.poll()
        {
            *self = Work::Done(result);
            return true;
        }
        false
    }
}

pub struct Tab {
    pub id: u64,
    pub page: Page,
    pub path: PathBuf,
    pub back: Vec<(Page, PathBuf)>,
    pub forward: Vec<(Page, PathBuf)>,

    /// Everything in the folder, sorted.
    pub entries: Vec<Entry>,
    /// What a recursive search found, sorted.
    pub results: Vec<Entry>,
    /// Whether `results` is on screen, and not `entries`.
    pub in_results: bool,
    /// The visible ones, as indices into `items()`.
    pub view: Vec<usize>,
    pub selected: HashSet<PathBuf>,
    /// The item that the arrow keys move from.
    pub cursor: Option<PathBuf>,
    /// The fixed end of a range that Shift extends.
    pub anchor: Option<PathBuf>,

    pub query: String,
    pub query_changed_at: Option<f64>,
    pub search: Option<Search>,
    pub merged_at: f64,

    pub loading: bool,
    /// Counts loads, so that the result of an old one can be told apart.
    pub generation: u64,
    /// When a change on disk was noticed that hasn't been loaded yet.
    pub stale_since: Option<f64>,
    pub error: Option<String>,
    pub scroll_to_cursor: bool,
    pub path_edit: Option<String>,
    pub focus_path_edit: bool,
    /// Items to select once they show up.
    pub select_when_loaded: Vec<PathBuf>,
    /// Where each folder was left, to select the same item when coming back.
    left_at: HashMap<PathBuf, PathBuf>,
    pub marquee: Option<eframe::egui::Pos2>,

    pub usage: Option<Work<Node>>,
    pub duplicates: Option<Work<Vec<Duplicates>>>,
    pub marked: HashSet<PathBuf>,
    pub other: PathBuf,
    pub compare: Option<Work<Comparison>>,
    /// For each difference, whether to copy it to the right, to the left, or not.
    pub choices: Vec<Option<bool>>,
    pub bin: Option<Work<Result<Vec<TrashItem>, String>>>,
    pub sizes: Option<FolderSizes>,
}

impl Tab {
    pub fn new(id: u64) -> Tab {
        Tab {
            id,
            page: Page::Home,
            path: PathBuf::new(),
            back: Vec::new(),
            forward: Vec::new(),
            entries: Vec::new(),
            results: Vec::new(),
            in_results: false,
            view: Vec::new(),
            selected: HashSet::new(),
            cursor: None,
            anchor: None,
            query: String::new(),
            query_changed_at: None,
            search: None,
            merged_at: 0.0,
            loading: false,
            generation: 0,
            stale_since: None,
            error: None,
            scroll_to_cursor: false,
            path_edit: None,
            focus_path_edit: false,
            select_when_loaded: Vec::new(),
            left_at: HashMap::new(),
            marquee: None,
            usage: None,
            duplicates: None,
            marked: HashSet::new(),
            other: PathBuf::new(),
            compare: None,
            choices: Vec::new(),
            bin: None,
            sizes: None,
        }
    }

    /// Clears what belongs to the old location. The caller loads the new one.
    pub fn enter(&mut self, page: Page, path: PathBuf) {
        if let Some(cursor) = self.cursor.take() {
            self.left_at.insert(self.path.clone(), cursor);
        }
        // Coming from a subfolder, select it.
        let child = self.path.ancestors().find(|a| a.parent() == Some(&path)).map(Path::to_path_buf);
        let last = child.or_else(|| self.left_at.get(&path).cloned());
        self.select_when_loaded = last.into_iter().collect();
        self.page = page;
        self.path = path;
        self.entries.clear();
        self.view.clear();
        self.selected.clear();
        self.anchor = None;
        self.error = None;
        self.path_edit = None;
        self.usage = None;
        self.duplicates = None;
        self.marked.clear();
        self.compare = None;
        self.choices.clear();
        self.bin = None;
        self.sizes = None;
        self.stop_search();
        self.query.clear();
    }

    pub fn stop_search(&mut self) {
        self.search = None;
        self.results.clear();
        self.in_results = false;
        self.query_changed_at = None;
    }

    /// Whether files are listed: those of a folder, or those found from the
    /// home page.
    pub fn shows_files(&self) -> bool {
        self.page == Page::Folder || (self.page == Page::Home && !self.query.trim().is_empty())
    }

    pub fn title(&self) -> String {
        let name = |path: &Path| path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        if self.page == Page::Compare {
            return format!("{} – {}", name(&self.path), name(&self.other));
        }
        match self.page {
            Page::Home => return crate::i18n::t("ui.home").to_string(),
            Page::RecycleBin => return crate::i18n::t("ui.recycle_bin").to_string(),
            _ => {}
        }
        self.path.file_name().map_or_else(|| self.path.display().to_string(), |n| n.to_string_lossy().into_owned())
    }

    pub fn items(&self) -> &[Entry] {
        if self.in_results { &self.results } else { &self.entries }
    }

    pub fn len(&self) -> usize {
        self.view.len()
    }

    pub fn is_empty(&self) -> bool {
        self.view.is_empty()
    }

    pub fn get(&self, row: usize) -> Option<&Entry> {
        self.items().get(*self.view.get(row)?)
    }

    pub fn rebuild(&mut self, show_hidden: bool) {
        let query = Query::parse(&self.query);
        self.view = if self.in_results {
            (0..self.results.len()).collect()
        } else {
            // Content is only searched in the background.
            let name_only = Query { content: None, ..query };
            (0..self.entries.len())
                .filter(|&i| {
                    let e = &self.entries[i];
                    (show_hidden || !e.hidden) && name_only.matches(e)
                })
                .collect()
        };
    }

    pub fn sort(&mut self, sort: Sort, show_hidden: bool) {
        sort_entries(&mut self.entries, sort);
        sort_entries(&mut self.results, sort);
        self.rebuild(show_hidden);
    }

    pub fn row_of(&self, path: &Path) -> Option<usize> {
        self.view.iter().position(|&i| self.items()[i].path == path)
    }

    pub fn selection(&self) -> Vec<&Entry> {
        if self.selected.is_empty() {
            return Vec::new();
        }
        self.view.iter().map(|&i| &self.items()[i]).filter(|e| self.selected.contains(&e.path)).collect()
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.selection().into_iter().map(|e| e.path.clone()).collect()
    }

    pub fn select_only(&mut self, row: usize) {
        if let Some(path) = self.get(row).map(|e| e.path.clone()) {
            self.selected = HashSet::from([path.clone()]);
            self.cursor = Some(path.clone());
            self.anchor = Some(path);
        }
    }

    pub fn toggle(&mut self, row: usize) {
        if let Some(path) = self.get(row).map(|e| e.path.clone()) {
            if !self.selected.remove(&path) {
                self.selected.insert(path.clone());
            }
            self.cursor = Some(path.clone());
            self.anchor = Some(path);
        }
    }

    pub fn extend_to(&mut self, row: usize) {
        let from = self.anchor.as_ref().and_then(|a| self.row_of(a)).unwrap_or(row);
        let range = from.min(row)..=from.max(row);
        self.selected = range.filter_map(|r| Some(self.get(r)?.path.clone())).collect();
        self.cursor = self.get(row).map(|e| e.path.clone());
        if self.anchor.is_none() {
            self.anchor = self.cursor.clone();
        }
    }

    /// Moves the cursor by `delta` rows, as an arrow key does.
    pub fn step(&mut self, delta: isize, extend: bool) {
        if self.is_empty() {
            return;
        }
        let last = self.len() - 1;
        let row = match self.cursor.as_ref().and_then(|c| self.row_of(c)) {
            Some(row) => row.saturating_add_signed(delta).min(last),
            // Home and End go all the way, even when nothing is selected yet.
            None if delta.unsigned_abs() > last => {
                if delta < 0 {
                    0
                } else {
                    last
                }
            }
            None if delta < 0 => last,
            None => 0,
        };
        if extend {
            self.extend_to(row)
        } else {
            self.select_only(row)
        }
        self.scroll_to_cursor = true;
    }

    /// Selects the next item whose name starts with `prefix`.
    pub fn jump_to(&mut self, prefix: &str, advance: bool) {
        let prefix = crate::model::fold(prefix);
        let start = self.cursor.as_ref().and_then(|c| self.row_of(c)).map_or(0, |r| r + usize::from(advance));
        let n = self.len();
        let hit = (0..n).map(|k| (start + k) % n).find(|&r| self.get(r).is_some_and(|e| e.fold.starts_with(&prefix)));
        if let Some(row) = hit {
            self.select_only(row);
            self.scroll_to_cursor = true;
        }
    }

    /// Drops selected items that no longer exist, and selects awaited ones.
    pub fn refresh_selection(&mut self) {
        if !self.select_when_loaded.is_empty() {
            let wanted = std::mem::take(&mut self.select_when_loaded);
            let found: Vec<PathBuf> = wanted.into_iter().filter(|p| self.row_of(p).is_some()).collect();
            if let Some(first) = found.first() {
                self.cursor = Some(first.clone());
                self.anchor = Some(first.clone());
                self.selected = found.into_iter().collect();
                self.scroll_to_cursor = true;
            }
        }
        if !self.selected.is_empty() {
            let here: HashSet<&PathBuf> = self.view.iter().map(|&i| &self.items()[i].path).collect();
            let gone: Vec<PathBuf> = self.selected.iter().filter(|p| !here.contains(p)).cloned().collect();
            for path in gone {
                self.selected.remove(&path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(names: &[&str]) -> (tempfile::TempDir, Tab) {
        let dir = tempfile::tempdir().unwrap();
        for name in names {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let mut tab = Tab::new(1);
        tab.enter(Page::Folder, dir.path().to_path_buf());
        tab.entries = crate::model::read_dir(dir.path()).unwrap();
        tab.sort(Sort::default(), true);
        (dir, tab)
    }

    fn names(tab: &Tab) -> Vec<&str> {
        tab.selection().into_iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn keyboard_selection() {
        let (_dir, mut tab) = tab(&["a", "b", "c", "d"]);
        tab.step(100, false);
        assert_eq!(names(&tab), ["d"]);
        tab.cursor = None;
        tab.step(-100, false);
        assert_eq!(names(&tab), ["a"]);
        tab.cursor = None;
        tab.step(1, false);
        assert_eq!(names(&tab), ["a"]);
        tab.step(1, false);
        tab.step(1, true);
        tab.step(1, true);
        assert_eq!(names(&tab), ["b", "c", "d"]);
        tab.step(-1, true);
        assert_eq!(names(&tab), ["b", "c"]);
        tab.toggle(0);
        assert_eq!(names(&tab), ["a", "b", "c"]);
        tab.step(100, false);
        assert_eq!(names(&tab), ["d"]);
        tab.jump_to("B", false);
        assert_eq!(names(&tab), ["b"]);
    }

    #[test]
    fn filtering_and_vanished_files() {
        let (_dir, mut tab) = tab(&["one.txt", "two.txt", "three.png"]);
        tab.select_only(0);
        tab.query = "ext:png".into();
        tab.rebuild(true);
        assert_eq!(tab.len(), 1);
        // Hidden items can't be acted on by accident.
        assert!(names(&tab).is_empty());
        tab.refresh_selection();
        assert!(tab.selected.is_empty());
    }

    #[test]
    fn going_up_selects_the_folder_you_left() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("x/y")).unwrap();
        let mut tab = Tab::new(1);
        tab.enter(Page::Folder, dir.path().join("x/y"));
        tab.enter(Page::Folder, dir.path().to_path_buf());
        assert_eq!(tab.select_when_loaded, [dir.path().join("x")]);
    }
}
