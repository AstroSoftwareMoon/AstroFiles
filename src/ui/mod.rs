//! The user interface. `App` holds the state. The other files draw parts of it
//! and queue `Action`s, which run once the frame is laid out.

mod bin;
mod chrome;
mod commands;
mod compare;
mod details;
mod dialogs;
mod files;
mod forms;
mod glyphs;
mod goto;
mod icons;
mod quick;
mod setup;
mod tab;
mod theme;
mod tools;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui::{self, *};
use notify::Watcher;

use crate::analyze;
use crate::archive;
use crate::i18n::{self, t, tf};
use crate::index::Index;
use crate::model::{self, Entry, Sort, SortBy};
use crate::ops::{self, Conflict, Job, Op, Undo};
use crate::platform::{self, Drive, DriveKind};
use crate::preview::{self, Preview, Thumbnails, load_preview};
use crate::search::{Query, Search};
use crate::settings::{Settings, TAGS, Theme, View};
use commands::Cmd;
use dialogs::Dialog;
use icons::Icons;
use tab::{Page, Tab, Work};
use theme::Palette;

pub use icons::decode;
pub use setup::{SIZE as SETUP_SIZE, Setup};

pub enum Action {
    Run(Cmd),
    Open(PathBuf, bool),
    Go(Page, PathBuf),
    OpenTab(PathBuf),
    SelectTab(u64),
    CloseTab(u64),
    FocusPane(usize),
    SortBy(SortBy),
    Drop {
        from: Vec<PathBuf>,
        to: PathBuf,
        copy: bool,
    },
    Start(Op),
    Unfavorite(PathBuf),
    /// Shows a file in its folder.
    Reveal(PathBuf),
    /// Marks items with a color, or takes the mark away.
    Tag(Vec<PathBuf>, Option<u8>),
    /// Shows everything that has a color.
    ShowTag(u8),
    Dialog(Dialog),
}

enum Msg {
    Loaded {
        tab: u64,
        generation: u64,
        result: Result<Vec<Entry>, String>,
    },
    Changed(PathBuf),
    Drives(Vec<Drive>, Vec<PathBuf>),
    /// Marked items that don't exist any more.
    Gone(Vec<PathBuf>),
    Preview(PathBuf, Preview),
}

/// The files that are being dragged inside the program.
struct Dragged(Vec<PathBuf>);

struct Toast {
    text: String,
    is_error: bool,
    until: f64,
}

pub struct App {
    settings: Settings,
    p: Palette,
    icons: Icons,
    thumbs: Thumbnails,
    tabs: Vec<Tab>,
    /// The tabs on screen: one, or two side by side.
    panes: Vec<u64>,
    focus: usize,
    next_id: u64,
    closed: Vec<PathBuf>,
    actions: Vec<Action>,
    dialog: Option<Dialog>,
    drives: Vec<Drive>,
    drives_at: f64,
    /// Folders that are used a lot, for the home page.
    frequent: Vec<PathBuf>,
    /// Sizes of folders, and when they were measured.
    sizes: HashMap<PathBuf, (u64, f64)>,
    index: Option<Index>,
    /// The next index, while it's being filled.
    new_index: Option<Index>,
    index_at: f64,
    quick: Option<quick::Quick>,
    window: isize,
    /// What is about to be dragged out of the window.
    leaving: Option<Vec<PathBuf>>,
    /// When files were last dragged out of the window.
    dragged_at: Option<Instant>,
    release_pointer: bool,
    /// Input that waits for the next frame.
    later: Vec<Event>,
    jobs: Vec<Job>,
    undo: Vec<Undo>,
    toasts: Vec<Toast>,
    /// Files that were cut here, to draw them faded.
    cut: HashSet<PathBuf>,
    typed: String,
    typed_at: f64,
    focus_search: bool,
    /// The person's own folder.
    home: PathBuf,
    details: Option<(PathBuf, Option<std::time::SystemTime>, Option<Preview>)>,
    preview_job: details::TextCache,
    watcher: Option<notify::RecommendedWatcher>,
    watched: HashSet<PathBuf>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ctx: Context,
    rounded: bool,
    closing: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, settings: Settings, open: Vec<PathBuf>) -> App {
        let ctx = &cc.egui_ctx;
        theme::install_fonts(ctx);
        i18n::set_language(settings.language.as_deref());
        ctx.set_zoom_factor(settings.zoom);
        let (tx, rx) = unbounded();
        let watcher = {
            let (tx, ctx) = (tx.clone(), ctx.clone());
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                let Ok(event) = event else { return };
                if event.kind.is_access() {
                    return;
                }
                for path in event.paths {
                    let _ = tx.send(Msg::Changed(path));
                }
                ctx.request_repaint();
            })
            .ok()
        };
        let mut app = App {
            p: Palette::new(true, settings.accent),
            icons: Icons::new(ctx),
            thumbs: Thumbnails::new(ctx),
            tabs: Vec::new(),
            panes: Vec::new(),
            focus: 0,
            next_id: 1,
            closed: Vec::new(),
            actions: Vec::new(),
            dialog: None,
            drives: Vec::new(),
            drives_at: f64::NEG_INFINITY,
            frequent: Vec::new(),
            sizes: HashMap::new(),
            index: None,
            new_index: None,
            index_at: f64::NEG_INFINITY,
            quick: None,
            window: 0,
            leaving: None,
            dragged_at: None,
            release_pointer: false,
            later: Vec::new(),
            jobs: Vec::new(),
            undo: Vec::new(),
            toasts: Vec::new(),
            cut: HashSet::new(),
            typed: String::new(),
            typed_at: 0.0,
            focus_search: false,
            home: dirs::home_dir().unwrap_or_default(),
            details: None,
            preview_job: None,
            watcher,
            watched: HashSet::new(),
            tx,
            rx,
            ctx: ctx.clone(),
            rounded: false,
            closing: false,
            settings,
        };
        let mut paths = open;
        if paths.is_empty() && app.settings.restore_tabs {
            paths = app.settings.tabs.iter().filter(|p| p.is_dir()).cloned().collect();
        }
        for path in &paths {
            app.open_tab(Some(path.clone()));
        }
        if app.tabs.is_empty() {
            app.open_tab(None);
        }
        app.panes = vec![app.tabs[0].id];
        if !app.settings.tags.is_empty() {
            let (tx, marked) = (app.tx.clone(), app.settings.tags.keys().cloned().collect::<Vec<_>>());
            std::thread::spawn(move || {
                // Those on a drive that isn't plugged in may come back.
                let gone = |p: &PathBuf| p.symlink_metadata().is_err() && p.parent().is_some_and(Path::is_dir);
                let _ = tx.send(Msg::Gone(marked.into_iter().filter(gone).collect()));
            });
        }
        app
    }

    // ---- Tabs and navigation ----

    fn index(&self, id: u64) -> usize {
        self.tabs.iter().position(|t| t.id == id).unwrap_or(0)
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.index(self.panes[self.focus])]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        let i = self.index(self.panes[self.focus]);
        &mut self.tabs[i]
    }

    fn open_tab(&mut self, path: Option<PathBuf>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let at = if self.panes.is_empty() { self.tabs.len() } else { self.index(self.panes[self.focus]) + 1 };
        self.tabs.insert(at.min(self.tabs.len()), Tab::new(id));
        if let Some(path) = path {
            self.enter(id, Page::Folder, path);
        }
        id
    }

    fn show_tab(&mut self, id: u64) {
        // A tab can be in only one pane.
        match self.panes.iter().position(|&p| p == id) {
            Some(pane) => self.focus = pane,
            None => self.panes[self.focus] = id,
        }
        self.typed.clear();
    }

    fn close_tab(&mut self, id: u64) {
        let i = self.index(id);
        let tab = self.tabs.remove(i);
        if tab.page != Page::Home {
            self.closed.push(tab.path);
        }
        if self.tabs.is_empty() {
            self.ctx.send_viewport_cmd(ViewportCommand::Close);
            self.open_tab(None);
        }
        if let Some(pane) = self.panes.iter().position(|&p| p == id) {
            let free = (0..self.tabs.len())
                .min_by_key(|&k| k.abs_diff(i))
                .into_iter()
                .chain(0..self.tabs.len())
                .map(|k| self.tabs[k].id)
                .find(|id| !self.panes.contains(id));
            match free {
                Some(next) => self.panes[pane] = next,
                None => {
                    self.panes.remove(pane);
                    self.focus = 0;
                }
            }
        }
    }

    /// Goes somewhere in the current tab, and remembers the way back.
    fn go(&mut self, page: Page, path: PathBuf) {
        let tab = self.tab_mut();
        let id = tab.id;
        if (tab.page, &tab.path) == (page, &path) {
            self.reload(id);
            return;
        }
        let here = (tab.page, tab.path.clone());
        tab.back.push(here);
        tab.forward.clear();
        if page == Page::Folder {
            self.settings.visit(&path);
        }
        self.enter(id, page, path);
    }

    fn enter(&mut self, id: u64, page: Page, path: PathBuf) {
        let i = self.index(id);
        self.tabs[i].enter(page, path);
        self.typed.clear();
        self.reload(id);
    }

    fn reload(&mut self, id: u64) {
        let sort = self.settings.sort;
        let i = self.index(id);
        let tab = &mut self.tabs[i];
        tab.stale_since = None;
        match tab.page {
            Page::Home => self.drives_at = f64::NEG_INFINITY,
            Page::Usage => tab.usage = Some(Work::Running(analyze::disk_usage(tab.path.clone()))),
            Page::Duplicates => {
                tab.marked.clear();
                tab.duplicates = Some(Work::Running(analyze::duplicates(tab.path.clone())));
            }
            Page::Compare => {
                tab.compare = Some(Work::Running(crate::compare::compare(tab.path.clone(), tab.other.clone())));
            }
            Page::RecycleBin => {
                tab.marked.clear();
                tab.bin = Some(Work::Running(analyze::Task::spawn(|_| {
                    trash::os_limited::list().map_err(|e| e.to_string()).map(|mut items| {
                        items.sort_by_key(|i| std::cmp::Reverse(i.time_deleted));
                        items
                    })
                })));
            }
            Page::Folder => {
                tab.generation += 1;
                tab.loading = true;
                let (generation, path) = (tab.generation, tab.path.clone());
                let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                std::thread::spawn(move || {
                    let result = model::read_dir(&path).map_err(|e| e.to_string()).map(|mut entries| {
                        model::sort_entries(&mut entries, sort);
                        entries
                    });
                    let _ = tx.send(Msg::Loaded { tab: id, generation, result });
                    ctx.request_repaint();
                });
            }
        }
    }

    fn go_back(&mut self, forward: bool) {
        let tab = self.tab_mut();
        let id = tab.id;
        let here = (tab.page, tab.path.clone());
        let (from, to) = if forward { (&mut tab.forward, &mut tab.back) } else { (&mut tab.back, &mut tab.forward) };
        if let Some((page, path)) = from.pop() {
            to.push(here);
            self.enter(id, page, path);
        }
    }

    fn go_up(&mut self) {
        let tab = self.tab();
        match (tab.page, tab.path.parent().map(Path::to_path_buf)) {
            (Page::Home, _) => {}
            (Page::Compare, _) => self.go(Page::Folder, self.tab().path.clone()),
            (page, Some(parent)) if !parent.as_os_str().is_empty() => self.go(page, parent),
            _ => self.go(Page::Home, PathBuf::new()),
        }
    }

    /// Folders open here and files in their program.
    fn open_path(&mut self, path: PathBuf, is_dir: bool) {
        if is_dir {
            self.go(Page::Folder, path);
        } else if let Err(e) = platform::open(&path) {
            self.toast(format!("{}: {e}", path.display()), true);
        }
    }

    // ---- Messages and background work ----

    fn toast(&mut self, text: String, is_error: bool) {
        let seconds = if is_error { 8.0 } else { 3.0 };
        let until = self.ctx.input(|i| i.time) + seconds;
        self.toasts.push(Toast { text, is_error, until });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    fn start(&mut self, op: Op) {
        let ctx = self.ctx.clone();
        self.jobs.push(ops::start(op, move || ctx.request_repaint()));
    }

    /// Copies or moves, and asks first if something would be overwritten.
    fn transfer(&mut self, from: Vec<PathBuf>, to: PathBuf, moving: bool) {
        let taken: Vec<String> = from
            .iter()
            .filter(|f| f.parent() != Some(&to))
            .filter_map(|f| f.file_name())
            .filter(|n| to.join(n).exists())
            .map(|n| n.to_string_lossy().into_owned())
            .collect();
        if taken.is_empty() {
            let conflict = Conflict::KeepBoth;
            self.start(if moving { Op::Move { from, to, conflict } } else { Op::Copy { from, to, conflict } });
        } else {
            self.dialog = Some(Dialog::Conflict { from, to, moving, taken });
        }
    }

    fn poll(&mut self, now: f64) {
        let mut changed: HashSet<PathBuf> = HashSet::new();
        let mut loaded = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Loaded { tab: id, generation, result } => {
                    let hidden = self.settings.show_hidden;
                    let sort = self.settings.sort;
                    let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id && t.generation == generation) else {
                        continue;
                    };
                    tab.loading = false;
                    match result {
                        Ok(entries) => {
                            tab.entries = entries;
                            tab.error = None;
                            if self.settings.folder_sizes {
                                // The last ones, until they are measured again.
                                for entry in tab.entries.iter_mut().filter(|e| e.is_dir) {
                                    entry.size = self.sizes.get(&entry.path).map_or(0, |s| s.0);
                                }
                                loaded.push(id);
                            }
                            // The order may have been changed while it loaded.
                            model::sort_entries(&mut tab.entries, sort);
                            if !tab.in_results {
                                tab.rebuild(hidden);
                                tab.refresh_selection();
                            }
                        }
                        Err(e) => {
                            tab.entries.clear();
                            tab.view.clear();
                            tab.error = Some(e);
                        }
                    }
                }
                Msg::Changed(path) => {
                    changed.insert(path);
                }
                Msg::Gone(paths) => self.settings.tags.retain(|path, _| !paths.contains(path)),
                Msg::Drives(drives, frequent) => {
                    self.drives = drives;
                    self.frequent = frequent;
                }
                Msg::Preview(path, preview) => {
                    if let Some((current, _, slot)) = &mut self.details
                        && *current == path
                    {
                        *slot = Some(preview);
                        self.preview_job = None;
                    }
                }
            }
        }
        for id in loaded {
            self.measure_folders(id, now);
        }
        self.poll_sizes(now);
        for tab in self.tabs.iter_mut().filter(|t| t.page == Page::Folder) {
            if tab.stale_since.is_none() && changed.iter().any(|p| p.parent() == Some(&tab.path)) {
                tab.stale_since = Some(now);
            }
        }
        // Wait a little, since changes tend to come in bursts.
        let stale: Vec<u64> = self
            .tabs
            .iter()
            .filter(|t| !t.loading && t.stale_since.is_some_and(|s| now - s > 0.25))
            .map(|t| t.id)
            .collect();
        for id in stale {
            self.reload(id);
        }
        if self.tabs.iter().any(|t| t.stale_since.is_some()) {
            self.ctx.request_repaint_after(Duration::from_millis(120));
        }
        self.poll_searches(now);
        for tab in &mut self.tabs {
            let working = tab.usage.as_mut().is_some_and(|w| !w.poll() && matches!(w, Work::Running(_)))
                | tab.duplicates.as_mut().is_some_and(|w| !w.poll() && matches!(w, Work::Running(_)))
                | tab.bin.as_mut().is_some_and(|w| !w.poll() && matches!(w, Work::Running(_)))
                | tab.compare.as_mut().is_some_and(|w| {
                    let done = w.poll();
                    if done && let Work::Done(found) = w {
                        tab.choices = found.diffs.iter().map(|d| compare::suggest(d.state, true, true)).collect();
                    }
                    !done && matches!(w, Work::Running(_))
                });
            if working {
                self.ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        self.poll_index(now);
        self.poll_jobs();
        if now - self.drives_at > 15.0 {
            self.drives_at = now;
            let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
            let known: HashSet<PathBuf> =
                self.icons.places.iter().map(|p| p.0.clone()).chain(self.settings.favorites.iter().cloned()).collect();
            let used = self.settings.frequent();
            // A network drive can take seconds to answer.
            std::thread::spawn(move || {
                let drives = platform::drives();
                let frequent = used
                    .into_iter()
                    .map(|u| u.0)
                    .filter(|p| p.parent().is_some() && !known.contains(p))
                    .take(20)
                    .filter(|p| p.is_dir())
                    .take(8)
                    .collect();
                let _ = tx.send(Msg::Drives(drives, frequent));
                ctx.request_repaint();
            });
        }
    }

    fn poll_searches(&mut self, now: f64) {
        let hidden = self.settings.show_hidden;
        let sort = self.settings.sort;
        for tab in &mut self.tabs {
            if tab.query_changed_at.is_some_and(|at| now - at > 0.2) {
                tab.query_changed_at = None;
                let query = Query::parse(&tab.query);
                if !query.is_empty() {
                    tab.results.clear();
                    tab.merged_at = now;
                    tab.search = Some(match query.tag {
                        // Marked items are found wherever they are.
                        Some(tag) => {
                            let marked = self.settings.tags.iter().filter(|t| *t.1 == tag).map(|t| t.0.clone());
                            Search::among(marked.collect(), query)
                        }
                        // From the home page, the person's own files and then all drives.
                        None if tab.page == Page::Home => {
                            let drives = self.drives.iter().filter(|d| !matches!(d.kind, DriveKind::Network));
                            let roots: Vec<PathBuf> =
                                dirs::home_dir().into_iter().chain(drives.map(|d| d.path.clone())).collect();
                            Search::start(roots, query, hidden)
                        }
                        None => Search::start(vec![tab.path.clone()], query, hidden),
                    });
                }
            } else if tab.query_changed_at.is_some() {
                self.ctx.request_repaint_after(Duration::from_millis(60));
            }
            let Some(search) = &tab.search else { continue };
            let done = search.is_done();
            // Sorting on every frame would be wasteful.
            if done || now - tab.merged_at > 0.15 {
                tab.merged_at = now;
                let before = tab.results.len();
                tab.results.extend(search.results.try_iter());
                let drained = search.results.is_empty();
                if done && drained {
                    tab.search = None;
                }
                if tab.results.len() > before || done {
                    tab.in_results = true;
                    model::sort_entries(&mut tab.results, sort);
                    tab.rebuild(hidden);
                }
            }
            if tab.search.is_some() {
                self.ctx.request_repaint_after(Duration::from_millis(80));
            }
        }
    }

    fn poll_jobs(&mut self) {
        let (finished, running): (Vec<Job>, Vec<Job>) =
            std::mem::take(&mut self.jobs).into_iter().partition(|j| j.progress.is_finished());
        self.jobs = running;
        if !self.jobs.is_empty() {
            self.ctx.request_repaint_after(Duration::from_millis(60));
        }
        for job in finished {
            let errors = job.progress.errors.lock().unwrap().clone();
            if let Some(first) = errors.first() {
                let more = if errors.len() > 1 { format!("  (+{})", errors.len() - 1) } else { String::new() };
                self.toast(format!("{first}{more}"), true);
            }
            if job.progress.is_locked()
                && let Some((archive, to, tried)) = job.extracting
            {
                self.dialog = Some(Dialog::Password { archive, to, password: String::new(), wrong: tried });
                continue;
            }
            self.undo.extend(job.progress.undo());
            self.settings.follow(&job.progress.moves());
            let results = job.progress.results();
            for i in 0..self.tabs.len() {
                let tab = &mut self.tabs[i];
                let here: Vec<PathBuf> = results.iter().filter(|r| r.parent() == Some(&tab.path)).cloned().collect();
                if !here.is_empty() {
                    tab.select_when_loaded = here;
                }
                if let Some(Work::Done(groups)) = &mut tab.duplicates {
                    for group in groups.iter_mut() {
                        group.paths.retain(|(p, _)| p.exists());
                    }
                    groups.retain(|g| g.paths.len() > 1);
                    tab.marked.retain(|p| p.exists());
                }
                if tab.in_results {
                    tab.results.retain(|e| e.path.symlink_metadata().is_ok());
                    tab.rebuild(self.settings.show_hidden);
                }
                if matches!(tab.page, Page::Folder | Page::Compare | Page::RecycleBin) {
                    let id = tab.id;
                    self.reload(id);
                }
            }
            self.drives_at = f64::NEG_INFINITY;
        }
    }

    /// Starts to measure the folders of a tab that weren't measured lately.
    fn measure_folders(&mut self, id: u64, now: f64) {
        let i = self.index(id);
        let dirs: Vec<PathBuf> = self.tabs[i]
            .entries
            .iter()
            .filter(|e| e.is_dir && !e.is_link && self.sizes.get(&e.path).is_none_or(|s| now - s.1 > 60.0))
            .map(|e| e.path.clone())
            .collect();
        let ctx = self.ctx.clone();
        self.tabs[i].sizes = (!dirs.is_empty())
            .then(|| analyze::FolderSizes::start(dirs, move || ctx.request_repaint_after(Duration::from_millis(50))));
    }

    fn poll_sizes(&mut self, now: f64) {
        let by_size = self.settings.sort.by == SortBy::Size;
        for tab in &mut self.tabs {
            let Some(sizes) = &tab.sizes else { continue };
            let found: HashMap<PathBuf, u64> = sizes.results.try_iter().collect();
            if found.is_empty() {
                continue;
            }
            let mut missing = false;
            for entry in tab.entries.iter_mut().filter(|e| e.is_dir) {
                match found.get(&entry.path) {
                    Some(&size) => entry.size = size,
                    None => missing |= !self.sizes.contains_key(&entry.path) && !entry.is_link,
                }
            }
            self.sizes.extend(found.into_iter().map(|(path, size)| (path, (size, now))));
            if by_size && !missing {
                tab.sort(self.settings.sort, self.settings.show_hidden);
            }
        }
        if self.sizes.len() > 50_000 {
            self.sizes.clear();
        }
    }

    /// Watches exactly the folders that are open.
    fn update_watches(&mut self) {
        let Some(watcher) = &mut self.watcher else { return };
        let wanted: HashSet<PathBuf> =
            self.tabs.iter().filter(|t| t.page == Page::Folder).map(|t| t.path.clone()).collect();
        if wanted == self.watched {
            return;
        }
        for path in self.watched.difference(&wanted) {
            let _ = watcher.unwatch(path);
        }
        for path in wanted.difference(&self.watched) {
            let _ = watcher.watch(path, notify::RecursiveMode::NonRecursive);
        }
        self.watched = wanted;
    }

    // ---- Commands ----

    /// Whether a command makes sense now, to gray it out if not.
    fn enabled(&self, cmd: Cmd) -> bool {
        let tab = self.tab();
        let folder = tab.shows_files();
        let some = folder && !tab.selected.is_empty();
        match cmd {
            Cmd::Open | Cmd::Cut | Cmd::Copy | Cmd::Rename | Cmd::Trash | Cmd::Delete | Cmd::Zip => some,
            Cmd::OpenInNewTab => some && tab.selection().iter().any(|e| e.is_dir),
            Cmd::OpenWith => some && tab.selection().iter().all(|e| !e.is_dir),
            Cmd::RunAsAdmin => {
                some && tab.selection().iter().all(|e| matches!(e.ext.as_str(), "exe" | "msi" | "bat" | "cmd"))
            }
            Cmd::Unzip => some && tab.selection().iter().all(|e| !e.is_dir && archive::can_extract(&e.name)),
            Cmd::Compress => some,
            Cmd::Checksums => some && matches!(tab.selection().as_slice(), [one] if !one.is_dir),
            Cmd::Convert => some && tab.selection().iter().all(|e| !e.is_dir && preview::is_image(&e.ext)),
            Cmd::QuickLook => some && tab.selection().len() == 1,
            Cmd::MoreOptions => cfg!(windows) && (some || tab.page == Page::Folder),
            Cmd::Compare => self.compared().is_some(),
            Cmd::Terminal | Cmd::Duplicates if tab.page == Page::RecycleBin => false,
            Cmd::Usage => tab.page != Page::RecycleBin,
            Cmd::CopyPath | Cmd::Properties | Cmd::Terminal | Cmd::Favorite | Cmd::Duplicates => {
                some || !matches!(tab.page, Page::Home | Page::RecycleBin)
            }
            Cmd::Paste | Cmd::NewFolder | Cmd::NewFile => {
                tab.page == Page::Folder && !tab.in_results && tab.error.is_none()
            }
            Cmd::SelectAll | Cmd::InvertSelection => folder,
            Cmd::EditPath => true,
            Cmd::Undo => !self.undo.is_empty(),
            Cmd::Back => !tab.back.is_empty(),
            Cmd::Forward => !tab.forward.is_empty(),
            Cmd::Up => !matches!(tab.page, Page::Home | Page::RecycleBin),
            Cmd::ReopenTab => !self.closed.is_empty(),
            Cmd::SwitchPane => self.panes.len() > 1,
            Cmd::CopyToOther | Cmd::MoveToOther => {
                some && self.panes.len() > 1 && self.other_tab().is_some_and(|t| t.page == Page::Folder)
            }
            _ => true,
        }
    }

    /// The two folders to compare: those that are selected, or those on screen.
    fn compared(&self) -> Option<(PathBuf, PathBuf)> {
        let tab = self.tab();
        if tab.page != Page::Folder {
            return None;
        }
        if let [a, b] = tab.selection().as_slice()
            && a.is_dir
            && b.is_dir
        {
            return Some((a.path.clone(), b.path.clone()));
        }
        let shown: Vec<&Tab> = self.panes.iter().map(|&id| &self.tabs[self.index(id)]).collect();
        match shown.as_slice() {
            [a, b] if a.page == Page::Folder && b.page == Page::Folder && a.path != b.path => {
                Some((a.path.clone(), b.path.clone()))
            }
            // With one panel, the only other tab with a folder.
            [_] => {
                let mut others = self.tabs.iter().filter(|o| o.page == Page::Folder && o.path != tab.path);
                match (others.next(), others.next()) {
                    (Some(other), None) => Some((tab.path.clone(), other.path.clone())),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn other_tab(&self) -> Option<&Tab> {
        let id = *self.panes.get(1 - self.focus)?;
        self.tabs.iter().find(|t| t.id == id)
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Run(cmd) => {
                if self.enabled(cmd) {
                    self.run(cmd);
                }
            }
            Action::Open(path, is_dir) => self.open_path(path, is_dir),
            Action::Go(page, path) => self.go(page, path),
            Action::OpenTab(path) => {
                let id = self.open_tab(Some(path));
                self.show_tab(id);
            }
            Action::SelectTab(id) => self.show_tab(id),
            Action::CloseTab(id) => self.close_tab(id),
            Action::FocusPane(pane) => self.focus = pane.min(self.panes.len() - 1),
            Action::SortBy(by) => {
                let sort = &mut self.settings.sort;
                *sort = if sort.by == by {
                    Sort { by, descending: !sort.descending }
                } else {
                    // Newest and largest first are what one usually looks for.
                    Sort { by, descending: matches!(by, SortBy::Modified | SortBy::Size) }
                };
                self.resort();
            }
            Action::Drop { from, to, copy } => {
                let from: Vec<PathBuf> =
                    from.into_iter().filter(|f| *f != to && (copy || f.parent() != Some(&to))).collect();
                if !from.is_empty() {
                    self.transfer(from, to, !copy);
                }
            }
            Action::Start(op) => self.start(op),
            Action::Unfavorite(path) => self.settings.favorites.retain(|f| *f != path),
            Action::Reveal(path) => {
                if let Some(folder) = path.parent() {
                    self.go(Page::Folder, folder.to_path_buf());
                    self.tab_mut().select_when_loaded = vec![path];
                }
            }
            Action::Tag(paths, tag) => {
                for path in paths {
                    match tag {
                        Some(tag) => self.settings.tags.insert(path, tag),
                        None => self.settings.tags.remove(&path),
                    };
                }
                self.save_settings();
                // Lists of marked items have changed.
                for tab in self.tabs.iter_mut().filter(|t| t.query.contains("tag:")) {
                    tab.query_changed_at = Some(0.0);
                }
            }
            Action::ShowTag(tag) => {
                if self.tab().page != Page::Folder {
                    self.go(Page::Folder, dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));
                }
                self.tab_mut().query = format!("tag:{}", TAGS[tag as usize % TAGS.len()]);
                self.query_changed();
            }
            Action::Dialog(dialog) => self.dialog = Some(dialog),
        }
    }

    fn resort(&mut self) {
        for tab in &mut self.tabs {
            tab.sort(self.settings.sort, self.settings.show_hidden);
        }
    }

    fn run(&mut self, cmd: Cmd) {
        let selected = self.tab().selected_paths();
        let here = self.tab().path.clone();
        // Commands about a folder act on the selected one, or else on this one.
        let target = match self.tab().selection().as_slice() {
            [one] if one.is_dir => one.path.clone(),
            _ => here.clone(),
        };
        let mut shell_error = None;
        match cmd {
            Cmd::Open => {
                let items: Vec<(PathBuf, bool)> =
                    self.tab().selection().iter().map(|e| (e.path.clone(), e.is_dir)).collect();
                match items.as_slice() {
                    [(path, is_dir)] => self.open_path(path.clone(), *is_dir),
                    many => {
                        for (path, is_dir) in many.iter().take(20) {
                            if *is_dir {
                                self.open_tab(Some(path.clone()));
                            } else {
                                self.open_path(path.clone(), false);
                            }
                        }
                    }
                }
            }
            Cmd::OpenInNewTab => {
                let dirs: Vec<PathBuf> =
                    self.tab().selection().iter().filter(|e| e.is_dir).map(|e| e.path.clone()).collect();
                for dir in dirs.into_iter().take(20) {
                    let id = self.open_tab(Some(dir));
                    self.show_tab(id);
                }
            }
            Cmd::OpenWith => shell_error = selected.first().and_then(|p| platform::open_with(p).err()),
            Cmd::RunAsAdmin => shell_error = selected.first().and_then(|p| platform::run_as_admin(p).err()),
            Cmd::Cut | Cmd::Copy => {
                let cut = cmd == Cmd::Cut;
                if platform::clipboard_set(&selected, cut) {
                    self.toast(tf(if cut { "ui.cut_n" } else { "ui.copied_n" }, selected.len()), false);
                    self.cut = if cut { selected.into_iter().collect() } else { HashSet::new() };
                }
            }
            Cmd::Paste => {
                if let Some((from, cut)) = platform::clipboard_get() {
                    self.transfer(from, here, cut);
                    if cut {
                        platform::clipboard_clear();
                        self.cut.clear();
                    }
                }
            }
            Cmd::CopyPath => {
                let paths = if selected.is_empty() { vec![here] } else { selected };
                let lines: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
                self.ctx.copy_text(lines.join("\n"));
                self.toast(t("ui.path_copied").to_string(), false);
            }
            Cmd::Rename => match selected.as_slice() {
                [path] => self.dialog = Some(Dialog::rename(path)),
                _ => self.dialog = Some(Dialog::batch(selected)),
            },
            Cmd::Trash if !self.settings.confirm_trash => self.start(Op::Trash(selected)),
            Cmd::Trash | Cmd::Delete => {
                self.dialog = Some(Dialog::Delete { paths: selected, forever: cmd == Cmd::Delete });
            }
            Cmd::Undo => match self.undo.pop() {
                Some(Undo::Undelete(paths)) => self.start(Op::Undelete(paths)),
                Some(Undo::Rename(pairs)) => self.start_undo(Op::Rename(pairs)),
                Some(Undo::Trash(paths)) => {
                    let paths: Vec<PathBuf> = paths.into_iter().filter(|p| p.exists()).collect();
                    if !paths.is_empty() {
                        self.start(Op::Trash(paths));
                    }
                }
                None => {}
            },
            Cmd::NewFolder => self.dialog = Some(Dialog::new_item(here, true)),
            Cmd::NewFile => self.dialog = Some(Dialog::new_item(here, false)),
            Cmd::Zip => {
                let stem = match selected.as_slice() {
                    [one] => one.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
                    _ => self.tab().title(),
                };
                let dir = selected[0].parent().unwrap_or(&here).to_path_buf();
                let safe = stem.replace([':', '\\', '/'], "");
                let archive = ops::free_name(&dir.join(format!("{safe}.zip")));
                self.start(Op::Compress { from: selected, archive, password: None });
            }
            Cmd::Unzip => {
                for archive in selected {
                    let name = archive.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let to = archive.with_file_name(archive::stem(&name));
                    self.start(Op::Extract { archive, to, password: None });
                }
            }
            Cmd::SelectAll => {
                let tab = self.tab_mut();
                tab.selected = tab.view.iter().map(|&i| tab.items()[i].path.clone()).collect();
            }
            Cmd::InvertSelection => {
                let tab = self.tab_mut();
                let all = tab.view.iter().map(|&i| &tab.items()[i].path);
                tab.selected = all.filter(|p| !tab.selected.contains(*p)).cloned().collect();
            }
            Cmd::Favorite => {
                if let Some(i) = self.settings.favorites.iter().position(|f| *f == target) {
                    self.settings.favorites.remove(i);
                } else {
                    self.settings.favorites.push(target);
                }
            }
            Cmd::Terminal => shell_error = platform::open_terminal(&target).err(),
            Cmd::Properties => {
                let path = selected.first().unwrap_or(&here);
                shell_error = platform::show_properties(path).err();
            }
            Cmd::Back => self.go_back(false),
            Cmd::Forward => self.go_back(true),
            Cmd::Up => self.go_up(),
            Cmd::Home => self.go(Page::Home, PathBuf::new()),
            Cmd::Refresh => {
                let id = self.tab().id;
                self.reload(id);
            }
            Cmd::NewTab => {
                let id = self.open_tab(None);
                self.show_tab(id);
            }
            Cmd::CloseTab => {
                let id = self.tab().id;
                self.close_tab(id);
            }
            Cmd::ReopenTab => {
                if let Some(path) = self.closed.pop() {
                    let id = self.open_tab(Some(path));
                    self.show_tab(id);
                }
            }
            Cmd::NextTab | Cmd::PreviousTab => {
                let (n, i) = (self.tabs.len(), self.index(self.tab().id));
                let next = if cmd == Cmd::NextTab { i + 1 } else { i + n - 1 } % n;
                self.show_tab(self.tabs[next].id);
            }
            Cmd::Split => {
                if self.panes.len() > 1 {
                    self.panes = vec![self.panes[self.focus]];
                    self.focus = 0;
                } else {
                    let current = self.panes[0];
                    let i = self.index(current);
                    let next = match self.tabs.get(i + 1) {
                        Some(tab) => tab.id,
                        None => {
                            let path = (self.tab().page == Page::Folder).then_some(here);
                            self.open_tab(path)
                        }
                    };
                    self.panes = vec![current, next];
                }
            }
            Cmd::SwitchPane => self.focus = 1 - self.focus,
            Cmd::CopyToOther | Cmd::MoveToOther => {
                if let Some(to) = self.other_tab().map(|t| t.path.clone()) {
                    self.transfer(selected, to, cmd == Cmd::MoveToOther);
                }
            }
            Cmd::EditPath => {
                let tab = self.tab_mut();
                tab.path_edit = Some(tab.path.display().to_string());
                tab.focus_path_edit = true;
            }
            Cmd::Search => self.focus_search = true,
            Cmd::ListView => self.settings.view = View::List,
            Cmd::GridView => self.settings.view = View::Grid,
            Cmd::Hidden => {
                self.settings.show_hidden ^= true;
                self.resort();
            }
            Cmd::Details => self.settings.show_details ^= true,
            Cmd::Usage | Cmd::Duplicates => {
                let page = if cmd == Cmd::Usage { Page::Usage } else { Page::Duplicates };
                let path = if matches!(self.tab().page, Page::Home | Page::RecycleBin) {
                    self.drives.first().map(|d| d.path.clone())
                } else {
                    Some(target)
                };
                if let Some(path) = path {
                    self.go(page, path);
                }
            }
            Cmd::Theme => self.settings.theme = if self.p.dark { Theme::Light } else { Theme::Dark },
            Cmd::Settings => self.dialog = Some(Dialog::Settings),
            Cmd::Shortcuts => self.dialog = Some(Dialog::Shortcuts),
            Cmd::Palette => self.dialog = Some(Dialog::Palette { query: String::new(), row: 0 }),
            Cmd::About => self.dialog = Some(Dialog::About),
            Cmd::QuickLook => self.quick = Some(quick::Quick::default()),
            Cmd::GoTo => self.open_go_to(),
            Cmd::MoreOptions => {
                let paths = if selected.is_empty() { vec![here] } else { selected };
                let ctx = self.ctx.clone();
                platform::native_menu(self.window, paths, move || ctx.request_repaint());
            }
            Cmd::Compress => self.dialog = Some(Dialog::compress(selected, &self.tab().title())),
            Cmd::Checksums => self.dialog = selected.into_iter().next().map(Dialog::checksums),
            Cmd::Convert => self.dialog = Some(Dialog::convert(selected)),
            Cmd::FolderSizes => {
                self.settings.folder_sizes ^= true;
                for i in 0..self.tabs.len() {
                    self.tabs[i].sizes = None;
                    if self.tabs[i].page == Page::Folder {
                        self.reload(self.tabs[i].id);
                    }
                }
            }
            Cmd::Compare => {
                if let Some((left, right)) = self.compared() {
                    let id = self.open_tab(None);
                    let i = self.index(id);
                    self.tabs[i].other = right;
                    self.panes = vec![id];
                    self.focus = 0;
                    self.enter(id, Page::Compare, left);
                }
            }
            Cmd::RecycleBin => self.go(Page::RecycleBin, PathBuf::new()),
        }
        if let Some(e) = shell_error {
            // 1223: the person closed the administrator prompt.
            if e.raw_os_error() != Some(1223) {
                self.toast(e.to_string(), true);
            }
        }
    }

    /// An undo must not be undone by the next one.
    fn start_undo(&mut self, op: Op) {
        if let Op::Rename(pairs) = op {
            let (present, missing): (Vec<_>, Vec<_>) = pairs.into_iter().partition(|(now, _)| now.exists());
            if let Some((path, _)) = missing.first() {
                self.toast(tf("err.missing", path.display()), true);
            }
            if !present.is_empty() {
                let progress = ops::Progress::default();
                ops::run(Op::Rename(present), &progress);
                if let Some(e) = progress.errors.lock().unwrap().first() {
                    self.toast(e.clone(), true);
                }
                self.settings.follow(&progress.moves());
                for i in 0..self.tabs.len() {
                    if self.tabs[i].page == Page::Folder {
                        self.tabs[i].select_when_loaded = progress.results();
                        self.reload(self.tabs[i].id);
                    }
                }
            }
        }
    }

    fn keyboard(&mut self, ctx: &Context, now: f64) {
        if self.dialog.is_some() || ctx.text_edit_focused() || Popup::is_any_open(ctx) {
            return;
        }
        if self.quick.is_some() {
            let close = ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Space) || i.consume_key(Modifiers::NONE, Key::Escape)
            });
            if close {
                self.quick = None;
                return;
            }
        }
        // In the middle of a name, a space is part of it.
        let in_name = !self.typed.is_empty() && now - self.typed_at < 0.9 && ctx.input(|i| i.key_pressed(Key::Space));
        if !in_name && let Some(cmd) = ctx.input_mut(commands::pressed) {
            self.actions.push(Action::Run(cmd));
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace)) {
            self.actions.push(Action::Run(Cmd::Up));
        }
        for (button, cmd) in [(PointerButton::Extra1, Cmd::Back), (PointerButton::Extra2, Cmd::Forward)] {
            if ctx.input(|i| i.pointer.button_pressed(button)) {
                self.actions.push(Action::Run(cmd));
            }
        }
        let columns = self.grid_columns(ctx) as isize;
        let grid = self.settings.view == View::Grid;
        let tab = self.tab_mut();
        if !tab.shows_files() {
            return;
        }
        let shift = ctx.input(|i| i.modifiers.shift);
        let mut step = None;
        for (key, delta) in [
            (Key::ArrowUp, -columns),
            (Key::ArrowDown, columns),
            (Key::ArrowLeft, if grid { -1 } else { 0 }),
            (Key::ArrowRight, if grid { 1 } else { 0 }),
            (Key::PageUp, -columns * if grid { 4 } else { 15 }),
            (Key::PageDown, columns * if grid { 4 } else { 15 }),
            (Key::Home, -(isize::MAX / 2)),
            (Key::End, isize::MAX / 2),
        ] {
            let pressed =
                ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key) || i.consume_key(Modifiers::SHIFT, key));
            if pressed && delta != 0 {
                step = Some(delta);
            }
        }
        if let Some(delta) = step {
            tab.step(delta, shift);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if tab.query.is_empty() {
                tab.selected.clear();
            } else {
                tab.query.clear();
                self.query_changed();
                return;
            }
        }
        // Typing a name jumps to it.
        let text: String = ctx.input(|i| {
            i.events.iter().filter_map(|e| if let Event::Text(t) = e { Some(t.as_str()) } else { None }).collect()
        });
        if !text.is_empty() {
            if now - self.typed_at > 0.9 {
                self.typed.clear();
            }
            self.typed_at = now;
            let fresh = self.typed.is_empty();
            if !(fresh && text.trim().is_empty()) {
                self.typed.push_str(&text);
                let typed = self.typed.clone();
                self.tab_mut().jump_to(&typed, fresh);
            }
        }
    }

    fn query_changed(&mut self) {
        match self.tab().page {
            Page::Folder | Page::Home => {}
            // It only filters its list.
            Page::RecycleBin => return self.tab_mut().marked.clear(),
            // The others are about a folder, so show what's found in it.
            _ => {
                let (path, query) = (self.tab().path.clone(), std::mem::take(&mut self.tab_mut().query));
                self.go(Page::Folder, path);
                self.tab_mut().query = query;
            }
        }
        let hidden = self.settings.show_hidden;
        let now = self.ctx.input(|i| i.time);
        let tab = self.tab_mut();
        tab.search = None;
        let empty = tab.query.trim().is_empty();
        tab.query_changed_at = (!empty).then_some(now);
        // Until results arrive, filter what's on screen.
        if empty {
            tab.stop_search();
        } else {
            tab.in_results = false;
        }
        tab.rebuild(hidden);
        tab.refresh_selection();
    }

    fn accept_dropped_files(&mut self, ctx: &Context) {
        let (paths, copy) = ctx.input(|i| {
            let paths =
                i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| p.is_absolute()).collect();
            (paths, !i.modifiers.shift)
        });
        let paths: Vec<PathBuf> = paths;
        // Files that left this window and came back: the same as inside it.
        let copy = if self.dragged_at.is_some_and(|at| at.elapsed().as_secs_f32() < 1.0) {
            ctx.input(|i| i.modifiers.command)
        } else {
            copy
        };
        let tab = self.tab();
        if !paths.is_empty() && tab.page == Page::Folder && !tab.in_results {
            let to = tab.path.clone();
            self.actions.push(Action::Drop { from: paths, to, copy });
        }
    }

    fn save_settings(&mut self) {
        let tabs = self.tabs.iter().filter(|t| t.page == Page::Folder);
        self.settings.tabs = tabs.map(|t| t.path.clone()).collect();
        self.settings.zoom = self.ctx.zoom_factor();
        self.settings.save();
    }

    fn load_details(&mut self) {
        let tab = self.tab();
        let entry = match tab.selection().as_slice() {
            [one] => Some((*one).clone()),
            _ => None,
        };
        let wanted = entry.as_ref().map(|e| (&e.path, e.modified));
        if self.details.as_ref().map(|(p, m, _)| (p, *m)) == wanted {
            return;
        }
        self.preview_job = None;
        self.details = entry.map(|entry| {
            let key = (entry.path.clone(), entry.modified, None);
            let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let preview = load_preview(&entry);
                let _ = tx.send(Msg::Preview(entry.path, preview));
                ctx.request_repaint();
            });
            key
        });
    }
}

/// Takes away what follows once the pointer moves on after a button.
///
/// A press counts for what is under the pointer at the end of a frame. After a
/// slow one, that could be the file next to the one that was pressed.
fn split_after_button(events: &mut Vec<Event>) -> Vec<Event> {
    let mut button = None;
    let next = events.iter().position(|event| match event {
        Event::PointerButton { pos, .. } => {
            let elsewhere = button.is_some_and(|b| b != *pos);
            button = Some(*pos);
            elsewhere
        }
        Event::PointerMoved(pos) => button.is_some_and(|b| b != *pos),
        _ => false,
    });
    next.map_or_else(Vec::new, |n| events.split_off(n))
}

impl eframe::App for App {
    /// Shows between the panels, where egui leaves a little more room than the
    /// line that separates them if the screen scale isn't a whole number.
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        self.p.border.to_normalized_gamma_f32()
    }

    /// The clipboard keys arrive as plain keys, since files on the clipboard
    /// would otherwise go unnoticed. Text fields still need their events.
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        input.events.splice(0..0, std::mem::take(&mut self.later));
        if std::mem::take(&mut self.release_pointer) {
            // The other program got the release of the button, not this one.
            let pos = ctx.pointer_latest_pos().unwrap_or_default();
            let modifiers = ctx.input(|i| i.modifiers);
            let button = PointerButton::Primary;
            input.events.insert(0, Event::PointerButton { pos, button, pressed: false, modifiers });
        }
        self.later = split_after_button(&mut input.events);
        if !self.later.is_empty() {
            ctx.request_repaint();
        }
        if !ctx.text_edit_focused() {
            return;
        }
        for event in &mut input.events {
            let Event::Key { key, pressed: true, modifiers, .. } = event else { continue };
            if !modifiers.command || modifiers.shift || modifiers.alt {
                continue;
            }
            match key {
                Key::C => *event = Event::Copy,
                Key::X => *event = Event::Cut,
                Key::V => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
                _ => {}
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.style(&ctx, frame);
        self.poll(now);
        self.thumbs.update(&ctx);
        self.keyboard(&ctx, now);
        self.accept_dropped_files(&ctx);
        if self.settings.show_details || self.quick.is_some() {
            self.load_details();
        }

        self.title_bar(ui);
        self.toolbar(ui);
        self.status_bar(ui);
        self.sidebar(ui);
        if self.settings.show_details && self.tab().shows_files() && ui.available_width() > 620.0 {
            self.details_panel(ui);
        }
        CentralPanel::default()
            .frame(Frame::new().fill(self.p.bg).inner_margin(Margin::ZERO))
            .show(ui, |ui| self.panes(ui));
        self.quick_look(&ctx);
        self.dialogs(&ctx);
        self.overlays(&ctx, now);
        chrome::resize_edges(&ctx);

        let actions = std::mem::take(&mut self.actions);
        if !actions.is_empty() {
            // This frame is already drawn, so what they change needs another.
            ctx.request_repaint();
        }
        for action in actions {
            self.act(action);
        }
        self.update_watches();
        self.handle_close(&ctx);
        self.drag_out(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_settings();
    }

    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(30)
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        self.save_settings();
    }
}

impl App {
    /// Hands dragged files to Windows once the pointer is over something else, so
    /// that they can be dropped on other programs.
    fn drag_out(&mut self, ctx: &Context) {
        if let Some(paths) = self.leaving.take() {
            platform::drag_out(self.window, &paths);
            // This took as long as the person did.
            self.dragged_at = Some(Instant::now());
            self.release_pointer = true;
            ctx.request_repaint();
        } else if cfg!(windows)
            && DragAndDrop::has_payload_of_type::<Dragged>(ctx)
            && ctx.input(|i| i.pointer.primary_down())
            && platform::pointer_is_elsewhere(self.window)
            && let Some(dragged) = DragAndDrop::take_payload::<Dragged>(ctx)
        {
            ctx.stop_dragging();
            // The window stands still meanwhile, so draw it first without the label.
            self.leaving = Some(dragged.0.clone());
            ctx.request_repaint();
        }
    }

    fn style(&mut self, ctx: &Context, frame: &eframe::Frame) {
        ctx.set_theme(match self.settings.theme {
            Theme::System => ThemePreference::System,
            Theme::Light => ThemePreference::Light,
            Theme::Dark => ThemePreference::Dark,
        });
        let palette = Palette::new(ctx.theme() == egui::Theme::Dark, self.settings.accent);
        if (palette.dark, palette.accent) != (self.p.dark, self.p.accent) || !self.rounded {
            self.p = palette;
            palette.apply(ctx);
            self.preview_job = None;
        }
        if !self.rounded {
            self.rounded = true;
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = frame.window_handle()
                && let RawWindowHandle::Win32(handle) = handle.as_raw()
            {
                self.window = handle.hwnd.get();
                platform::round_corners(self.window);
            }
        }
        // The context is locked while its input is read.
        let zoom = ctx.zoom_factor();
        ctx.input(|i| {
            let viewport = i.viewport();
            self.settings.maximized = viewport.maximized.unwrap_or(false);
            if let Some(rect) = viewport.inner_rect
                && !self.settings.maximized
                && rect.width() > 300.0
            {
                self.settings.window = [rect.width() * zoom, rect.height() * zoom];
            }
        });
    }

    /// Leaving in the middle of a copy would cut it short, so ask.
    fn handle_close(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.jobs.is_empty() && !self.closing {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::Quit);
        }
    }

    fn panes(&mut self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        let n = self.panes.len();
        let gap = 1.0;
        let width = (area.width() - gap * (n - 1) as f32) / n as f32;
        for pane in 0..n {
            let min = area.min + vec2(pane as f32 * (width + gap), 0.0);
            let rect = Rect::from_min_size(min, vec2(width, area.height()));
            let id = self.panes[pane];
            let focused = n > 1 && pane == self.focus;
            ui.painter().rect_filled(rect, 0, self.p.panel);
            if focused {
                ui.painter().hline(rect.x_range(), rect.top() + 1.0, Stroke::new(2.0, self.p.accent));
            }
            if n > 1 && ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(rect) {
                // At once, so that this same click acts on the right pane.
                self.focus = pane;
            }
            let builder = UiBuilder::new().id_salt(("pane", id)).max_rect(rect);
            ui.scope_builder(builder, |ui| {
                ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                let i = self.index(id);
                match self.tabs[i].page {
                    _ if self.tabs[i].shows_files() => self.file_page(ui, i, n > 1),
                    Page::Home => self.home_page(ui),
                    Page::Folder => {}
                    Page::Usage => self.usage_page(ui, i),
                    Page::Duplicates => self.duplicates_page(ui, i),
                    Page::Compare => self.compare_page(ui, i),
                    Page::RecycleBin => self.bin_page(ui, i),
                }
            });
        }
    }
}

/// Counts of names, to find clashes in a batch rename.
fn count_names<'a>(names: impl Iterator<Item = &'a String>) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for name in names {
        *counts.entry(name.to_lowercase()).or_default() += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_stays_where_it_was() {
        let moved = |x: f32| Event::PointerMoved(pos2(x, 0.0));
        let button = |x: f32, pressed: bool| Event::PointerButton {
            pos: pos2(x, 0.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let split = |mut events: Vec<Event>| {
            let mut frames = Vec::new();
            while !events.is_empty() {
                let later = split_after_button(&mut events);
                frames.push(std::mem::replace(&mut events, later).len());
            }
            frames
        };
        assert_eq!(split(vec![moved(1.0), moved(2.0), button(2.0, true)]), [3]);
        assert_eq!(split(vec![button(2.0, true), button(2.0, false)]), [2]);
        assert_eq!(split(vec![moved(2.0), button(2.0, true), moved(3.0), moved(9.0), button(9.0, false)]), [2, 3]);
        assert_eq!(split(vec![button(2.0, true), button(5.0, false), moved(6.0)]), [1, 1, 1]);
    }
}
