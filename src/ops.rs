//! File operations that run in the background with progress, cancelling and undo.
//!
//! Rules that keep data safe:
//! - A copy is written under a temporary name and renamed once it is complete.
//! - A move between drives deletes an item only after all of it was copied.
//! - Nothing is overwritten unless the caller chose `Conflict::Replace`.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use trash::TrashItem;

use crate::archive::{self, Report};
use crate::images::{self, Convert};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Conflict {
    Skip,
    Replace,
    KeepBoth,
}

#[derive(Clone, Debug)]
pub enum Op {
    Copy {
        from: Vec<PathBuf>,
        to: PathBuf,
        conflict: Conflict,
    },
    Move {
        from: Vec<PathBuf>,
        to: PathBuf,
        conflict: Conflict,
    },
    Rename(Vec<(PathBuf, PathBuf)>),
    Trash(Vec<PathBuf>),
    Delete(Vec<PathBuf>),
    /// Copies each first path to the second, which may replace a file there.
    Sync(Vec<(PathBuf, PathBuf)>),
    /// Takes items out of the recycle bin again.
    Restore(Vec<TrashItem>),
    /// Takes back what was at these paths before it went to the recycle bin.
    Undelete(Vec<PathBuf>),
    /// Deletes items of the recycle bin for good.
    Purge(Vec<TrashItem>),
    Compress {
        from: Vec<PathBuf>,
        archive: PathBuf,
        password: Option<String>,
    },
    Extract {
        archive: PathBuf,
        to: PathBuf,
        password: Option<String>,
    },
    Convert(Vec<PathBuf>, Convert),
}

impl Op {
    pub fn key(&self) -> &'static str {
        match self {
            Op::Copy { .. } => "op.copy",
            Op::Move { .. } => "op.move",
            Op::Rename(_) => "op.rename",
            Op::Trash(_) => "op.trash",
            Op::Delete(_) => "op.delete",
            Op::Sync(_) => "op.copy",
            Op::Restore(_) | Op::Undelete(_) => "op.restore",
            Op::Purge(_) => "op.delete",
            Op::Compress { .. } => "op.zip",
            Op::Extract { .. } => "op.unzip",
            Op::Convert(..) => "op.convert",
        }
    }
}

/// How to reverse a finished operation.
#[derive(Clone, Debug, PartialEq)]
pub enum Undo {
    /// Rename each first path back to the second.
    Rename(Vec<(PathBuf, PathBuf)>),
    /// Send what was created to the recycle bin.
    Trash(Vec<PathBuf>),
    /// Take these out of the recycle bin.
    Undelete(Vec<PathBuf>),
}

#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
    finished: AtomicBool,
    pub current: Mutex<String>,
    pub errors: Mutex<Vec<String>>,
    created: Mutex<Vec<PathBuf>>,
    moved: Mutex<Vec<(PathBuf, PathBuf)>>,
    restored: Mutex<Vec<PathBuf>>,
    trashed: Mutex<Vec<PathBuf>>,
    locked: AtomicBool,
}

impl Progress {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0.0;
        }
        (self.done.load(Ordering::Relaxed) as f64 / total as f64).min(1.0) as f32
    }

    pub(crate) fn enter(&self, path: &Path) {
        let name = path.file_name().unwrap_or(path.as_os_str());
        *self.current.lock().unwrap() = name.to_string_lossy().into_owned();
    }

    pub(crate) fn fail(&self, path: &Path, error: impl std::fmt::Display) {
        self.errors.lock().unwrap().push(format!("{}: {error}", path.display()));
    }

    pub(crate) fn check(&self) -> io::Result<()> {
        if self.cancelled() { Err(io::ErrorKind::Interrupted.into()) } else { Ok(()) }
    }

    pub(crate) fn add_created(&self, path: PathBuf) {
        self.created.lock().unwrap().push(path);
    }

    pub(crate) fn error_count(&self) -> usize {
        self.errors.lock().unwrap().len()
    }

    pub(crate) fn truncate_errors(&self, len: usize) {
        self.errors.lock().unwrap().truncate(len);
    }

    /// An archive's password is missing or wrong.
    pub fn is_locked(&self) -> bool {
        self.locked.load(Ordering::Relaxed)
    }

    pub(crate) fn lock(&self) {
        self.locked.store(true, Ordering::Relaxed);
    }

    /// Where items were moved to, and where they were before.
    pub fn moves(&self) -> Vec<(PathBuf, PathBuf)> {
        self.moved.lock().unwrap().clone()
    }

    /// The top-level items that the operation left in the target folder.
    pub fn results(&self) -> Vec<PathBuf> {
        let mut out = self.created.lock().unwrap().clone();
        out.extend(self.moved.lock().unwrap().iter().map(|m| m.0.clone()));
        out.extend(self.restored.lock().unwrap().iter().cloned());
        out
    }

    pub fn undo(&self) -> Option<Undo> {
        let moved = self.moved.lock().unwrap().clone();
        let created = self.created.lock().unwrap().clone();
        if !moved.is_empty() {
            Some(Undo::Rename(moved))
        } else if !created.is_empty() {
            Some(Undo::Trash(created))
        } else {
            let trashed = self.trashed.lock().unwrap().clone();
            (!trashed.is_empty()).then_some(Undo::Undelete(trashed))
        }
    }
}

pub struct Job {
    pub key: &'static str,
    /// What an extraction was about, to repeat it with a password.
    pub extracting: Option<(PathBuf, PathBuf, bool)>,
    pub progress: Arc<Progress>,
}

/// Starts `op` on its own thread. `wake` is called when it ends.
pub fn start(op: Op, wake: impl FnOnce() + Send + 'static) -> Job {
    let progress = Arc::new(Progress::default());
    let extracting = match &op {
        Op::Extract { archive, to, password } => Some((archive.clone(), to.clone(), password.is_some())),
        _ => None,
    };
    let job = Job { key: op.key(), extracting, progress: progress.clone() };
    std::thread::spawn(move || {
        run(op, &progress);
        progress.finished.store(true, Ordering::Release);
        wake();
    });
    job
}

pub fn run(op: Op, p: &Progress) {
    match op {
        Op::Copy { from, to, conflict } => transfer(&from, &to, conflict, false, p),
        Op::Move { from, to, conflict } => transfer(&from, &to, conflict, true, p),
        Op::Rename(pairs) => rename_all(&pairs, p),
        Op::Trash(paths) => {
            p.total.store(1, Ordering::Relaxed);
            if let Err(e) = trash::delete_all(&paths) {
                p.errors.lock().unwrap().push(e.to_string());
            }
            *p.trashed.lock().unwrap() = paths.into_iter().filter(|path| !exists(path)).collect();
        }
        Op::Delete(paths) => {
            p.total.store(paths.len() as u64, Ordering::Relaxed);
            for path in &paths {
                if p.cancelled() {
                    break;
                }
                p.enter(path);
                if let Err(e) = delete(path) {
                    p.fail(path, e);
                }
                p.done.fetch_add(1, Ordering::Relaxed);
            }
        }
        Op::Sync(pairs) => sync(&pairs, p),
        Op::Restore(items) => restore(items, p),
        Op::Undelete(paths) => match trash::os_limited::list() {
            Ok(all) => {
                let latest = |path: &PathBuf| {
                    let place = path.parent().map(real)?.join(path.file_name()?);
                    let same = all.iter().filter(|i| i.original_path() == *path || i.original_path() == place);
                    same.max_by_key(|i| i.time_deleted).cloned()
                };
                for path in paths.iter().filter(|p| latest(p).is_none()) {
                    p.fail(path, "not in the recycle bin");
                }
                restore(paths.iter().filter_map(latest).collect(), p);
            }
            Err(e) => p.errors.lock().unwrap().push(e.to_string()),
        },
        Op::Purge(items) => {
            p.total.store(1, Ordering::Relaxed);
            if let Err(e) = trash::os_limited::purge_all(items) {
                p.errors.lock().unwrap().push(e.to_string());
            }
        }
        Op::Compress { from, archive, password } => archive::compress(&from, &archive, password.as_deref(), p),
        Op::Extract { archive, to, password } => archive::extract(&archive, &to, password.as_deref(), p),
        Op::Convert(paths, options) => images::convert_all(&paths, &options, p),
    }
}

/// One at a time, so that one whose place is taken doesn't stop the rest.
fn restore(items: Vec<TrashItem>, p: &Progress) {
    p.total.store(items.len().max(1) as u64, Ordering::Relaxed);
    for item in items {
        if p.cancelled() {
            break;
        }
        let path = item.original_path();
        p.enter(&path);
        match trash::os_limited::restore_all([item]) {
            Ok(()) => p.restored.lock().unwrap().push(path),
            Err(trash::Error::RestoreCollision { .. }) => p.fail(&path, io::Error::from(io::ErrorKind::AlreadyExists)),
            Err(e) => p.fail(&path, e),
        }
        p.done.fetch_add(1, Ordering::Relaxed);
    }
}

fn delete(path: &Path) -> io::Result<()> {
    let kind = fs::symlink_metadata(path)?.file_type();
    if kind.is_dir() {
        // Doesn't follow links inside.
        fs::remove_dir_all(path)
    } else {
        // On Windows a link to a folder is removed as a folder.
        fs::remove_file(path).or_else(|e| if kind.is_symlink() { fs::remove_dir(path) } else { Err(e) })
    }
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// The total size of files below `path`, counting at least 1 for each item so
/// that empty files move the progress bar too.
pub(crate) fn weight(path: &Path, p: &Progress) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else { return 1 };
    if !meta.is_dir() {
        return meta.len() + 1;
    }
    if p.cancelled() {
        return 1;
    }
    let children = fs::read_dir(path).into_iter().flatten().filter_map(Result::ok);
    1 + children.map(|e| weight(&e.path(), p)).sum::<u64>()
}

/// Resolves links and case as far as the path exists, to compare locations.
fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn transfer(from: &[PathBuf], to: &Path, conflict: Conflict, moving: bool, p: &Progress) {
    let real_to = real(to);
    let mut slow = Vec::new();
    for src in from {
        if p.cancelled() {
            return;
        }
        let Some(name) = src.file_name() else {
            p.fail(src, "invalid path");
            continue;
        };
        p.enter(src);
        let is_dir = fs::symlink_metadata(src).is_ok_and(|m| m.is_dir());
        if is_dir && real_to.starts_with(real(src)) {
            p.fail(src, "a folder can't be placed inside itself");
            continue;
        }
        let mut dst = to.join(name);
        let same_place = src.parent().is_some_and(|d| real(d) == real_to);
        if same_place && moving {
            continue;
        }
        if exists(&dst) {
            match if same_place { Conflict::KeepBoth } else { conflict } {
                Conflict::Skip => continue,
                Conflict::KeepBoth => dst = free_name(&dst),
                Conflict::Replace => {
                    slow.push((src, dst));
                    continue;
                }
            }
        }
        // A rename moves any amount of data at once, but only within a drive.
        if moving && fs::rename(src, &dst).is_ok() {
            p.moved.lock().unwrap().push((dst, src.clone()));
        } else {
            slow.push((src, dst));
        }
    }
    p.total.store(slow.iter().map(|(src, _)| weight(src, p)).sum::<u64>().max(1), Ordering::Relaxed);
    for (src, dst) in slow {
        let existed = exists(&dst);
        let errors = p.errors.lock().unwrap().len();
        let result = copy_tree(src, &dst, p);
        if p.cancelled() {
            return;
        }
        if let Err(e) = result {
            p.fail(src, e);
        }
        if !existed && exists(&dst) {
            p.created.lock().unwrap().push(dst);
        }
        if moving {
            // Undoing by deleting the copy would lose the data.
            p.created.lock().unwrap().clear();
            if p.errors.lock().unwrap().len() == errors
                && let Err(e) = delete(src)
            {
                p.fail(src, e);
            }
        }
    }
}

/// Doesn't delete anything, so items that exist only in the target stay.
fn sync(pairs: &[(PathBuf, PathBuf)], p: &Progress) {
    p.total.store(pairs.iter().map(|(from, _)| weight(from, p)).sum::<u64>().max(1), Ordering::Relaxed);
    for (from, to) in pairs {
        let new = !exists(to);
        let result = fs::create_dir_all(to.parent().unwrap_or(to)).and_then(|()| copy_tree(from, to, p));
        if p.cancelled() {
            return;
        }
        match result {
            Ok(()) if new => p.add_created(to.clone()),
            Ok(()) => {}
            Err(e) => p.fail(from, e),
        }
    }
}

/// Copies a file, or merges a folder into `dst`. Reports the errors inside a
/// folder and goes on.
fn copy_tree(src: &Path, dst: &Path, p: &Progress) -> io::Result<()> {
    p.check()?;
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        if fs::metadata(src)?.is_dir() {
            return Err(io::Error::other("links to folders aren't copied"));
        }
        return copy_file(src, dst, p);
    }
    if !meta.is_dir() {
        return copy_file(src, dst, p);
    }
    if !dst.is_dir() {
        fs::create_dir(dst)?;
    }
    p.done.fetch_add(1, Ordering::Relaxed);
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        if let Err(e) = copy_tree(&entry.path(), &dst.join(entry.file_name()), p) {
            p.check()?;
            p.fail(&entry.path(), e);
        }
    }
    Ok(())
}

fn copy_file(src: &Path, dst: &Path, p: &Progress) -> io::Result<()> {
    p.enter(src);
    if dst.is_dir() {
        return Err(io::Error::other("a folder with this name exists"));
    }
    let dir = dst.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let temp = temp_name(dir);
    let result = crate::platform::copy_file(src, &temp, p).and_then(|()| fs::rename(&temp, dst));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    p.done.fetch_add(1, Ordering::Relaxed);
    result
}

/// A name for a file that isn't complete yet, which no other operation uses.
pub(crate) fn temp_name(dir: &Path) -> PathBuf {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    free_name(&dir.join(format!(".astrofiles-{}-{n}.part", std::process::id())))
}

/// `name (2).ext`, `name (3).ext`, ... until one is free.
pub fn free_name(path: &Path) -> PathBuf {
    if !exists(path) {
        return path.to_path_buf();
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && !path.is_dir() => name.split_at(i),
        _ => (name.as_str(), ""),
    };
    (2u64..).map(|n| path.with_file_name(format!("{stem} ({n}){ext}"))).find(|p| !exists(p)).unwrap()
}

/// Why `name` can't be a file name on Windows, as a translation key.
pub fn name_problem(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() || name == "." || name == ".." {
        return Some("err.name_empty");
    }
    if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || name.chars().any(char::is_control) {
        return Some("err.name_chars");
    }
    if name.ends_with(['.', ' ']) {
        return Some("err.name_end");
    }
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered =
        |p: &str| stem.strip_prefix(p).is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'));
    if ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || numbered("COM") || numbered("LPT") {
        return Some("err.name_reserved");
    }
    None
}

/// Renames directly where the new name is free, and through a temporary name
/// where it isn't, so that swaps such as a→b, b→a work.
fn rename_all(pairs: &[(PathBuf, PathBuf)], p: &Progress) {
    p.total.store(pairs.len() as u64, Ordering::Relaxed);
    let mut middle = Vec::new();
    for (from, to) in pairs {
        p.done.fetch_add(1, Ordering::Relaxed);
        if from == to {
            continue;
        }
        p.enter(from);
        if !exists(to) {
            match fs::rename(from, to) {
                Ok(()) => p.moved.lock().unwrap().push((to.clone(), from.clone())),
                Err(e) => p.fail(from, e),
            }
            continue;
        }
        let temp = free_name(&from.with_file_name(format!(".astrofiles-rename-{}", middle.len())));
        match fs::rename(from, &temp) {
            Ok(()) => middle.push((temp, from, to)),
            Err(e) => p.fail(from, e),
        }
    }
    for (temp, from, to) in middle {
        let result =
            if exists(to) { Err(io::Error::from(io::ErrorKind::AlreadyExists)) } else { fs::rename(&temp, to) };
        match result {
            Ok(()) => p.moved.lock().unwrap().push((to.clone(), from.clone())),
            Err(e) => {
                p.fail(to, e);
                // `from` may be taken by now, so never overwrite it.
                let back = free_name(from);
                if let Err(e) = fs::rename(&temp, &back) {
                    p.fail(&temp, e);
                }
            }
        }
    }
}

/// What a batch rename replaces in the old names.
pub enum Find {
    Nothing,
    Text(String),
    /// The replacement can use groups, such as `$1`.
    Pattern(regex::Regex),
}

impl Find {
    /// `Err` has the reason why a pattern isn't valid.
    pub fn new(text: &str, pattern: bool) -> Result<Find, String> {
        if text.is_empty() {
            return Ok(Find::Nothing);
        }
        if !pattern {
            return Ok(Find::Text(text.to_string()));
        }
        regex::Regex::new(text).map(Find::Pattern).map_err(|e| match e {
            regex::Error::Syntax(text) => text.lines().last().unwrap_or_default().to_string(),
            other => other.to_string(),
        })
    }

    fn replace(&self, text: &str, with: &str) -> String {
        match self {
            Find::Nothing => text.to_string(),
            Find::Text(find) => text.replace(find, with),
            Find::Pattern(find) => find.replace_all(text, with).into_owned(),
        }
    }
}

/// The new names of a batch rename. `{n}` is the number, `{name}` the old name
/// without its extension and `{ext}` the extension.
pub fn batch_names(paths: &[PathBuf], pattern: &str, find: &Find, replace: &str, first: usize) -> Vec<String> {
    let width = (first + paths.len().saturating_sub(1)).to_string().len();
    paths
        .iter()
        .enumerate()
        .map(|(i, path)| {
            let old = path.file_name().unwrap_or_default().to_string_lossy();
            let (stem, ext) = match old.rfind('.') {
                Some(i) if i > 0 && !path.is_dir() => (&old[..i], &old[i + 1..]),
                _ => (&old[..], ""),
            };
            let stem = find.replace(stem, replace);
            let mut name = String::new();
            let mut rest = pattern;
            // One pass, so that a `{n}` inside an old name stays as it is.
            while let Some(open) = rest.find('{') {
                name.push_str(&rest[..open]);
                rest = &rest[open..];
                if let Some(r) = rest.strip_prefix("{n}") {
                    name.push_str(&format!("{:0width$}", first + i));
                    rest = r;
                } else if let Some(r) = rest.strip_prefix("{name}") {
                    name.push_str(&stem);
                    rest = r;
                } else if let Some(r) = rest.strip_prefix("{ext}") {
                    name.push_str(ext);
                    rest = r;
                } else {
                    name.push('{');
                    rest = &rest[1..];
                }
            }
            name.push_str(rest);
            if !ext.is_empty() && !pattern.contains("{ext}") {
                name.push('.');
                name.push_str(ext);
            }
            name
        })
        .collect()
}

/// Copies all of `from` into `to`, with progress.
pub fn pump(from: &mut impl Read, to: &mut impl Write, p: &impl Report) -> io::Result<()> {
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        p.check()?;
        match from.read(&mut buffer)? {
            0 => return Ok(()),
            n => {
                to.write_all(&buffer[..n])?;
                p.add(n as u64);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(op: Op) -> Progress {
        let p = Progress::default();
        run(op, &p);
        p
    }

    fn errors(p: &Progress) -> Vec<String> {
        p.errors.lock().unwrap().clone()
    }

    /// `src/a.txt`, `src/sub/b.txt` and an empty `dst`.
    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (src, dst) = (dir.path().join("src"), dir.path().join("dst"));
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::create_dir(&dst).unwrap();
        fs::write(src.join("a.txt"), "new a").unwrap();
        fs::write(src.join("sub/b.txt"), "b").unwrap();
        (dir, src, dst)
    }

    #[test]
    fn copies_a_tree_and_can_undo() {
        let (_dir, src, dst) = setup();
        let p = go(Op::Copy { from: vec![src.clone()], to: dst.clone(), conflict: Conflict::Skip });
        assert!(errors(&p).is_empty());
        assert_eq!(fs::read_to_string(dst.join("src/sub/b.txt")).unwrap(), "b");
        assert_eq!(p.undo(), Some(Undo::Trash(vec![dst.join("src")])));
        assert_eq!(p.fraction(), 1.0);
        let age = |p: &Path| fs::metadata(p).unwrap().modified().unwrap();
        assert_eq!(age(&src.join("a.txt")), age(&dst.join("src/a.txt")));
    }

    #[test]
    fn conflicts() {
        let (_dir, src, dst) = setup();
        fs::write(dst.join("a.txt"), "old").unwrap();
        let copy = |conflict| go(Op::Copy { from: vec![src.join("a.txt")], to: dst.clone(), conflict });
        copy(Conflict::Skip);
        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "old");
        copy(Conflict::KeepBoth);
        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "old");
        assert_eq!(fs::read_to_string(dst.join("a (2).txt")).unwrap(), "new a");
        let p = copy(Conflict::Replace);
        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "new a");
        // Undo must not delete a file that was there before.
        assert_eq!(p.undo(), None);
        assert_eq!(fs::read_dir(&dst).unwrap().count(), 2);
    }

    #[test]
    fn a_folder_cannot_enter_itself() {
        let (_dir, src, _) = setup();
        for conflict in [Conflict::Skip, Conflict::Replace, Conflict::KeepBoth] {
            let p = go(Op::Copy { from: vec![src.clone()], to: src.join("sub"), conflict });
            assert_eq!(errors(&p).len(), 1);
            let p = go(Op::Move { from: vec![src.clone()], to: src.clone(), conflict });
            assert_eq!(errors(&p).len(), 1);
        }
        assert!(src.join("sub/b.txt").exists());
    }

    #[test]
    fn copying_in_place_makes_a_second_file() {
        let (_dir, src, _) = setup();
        let from = vec![src.join("a.txt")];
        go(Op::Copy { from: from.clone(), to: src.clone(), conflict: Conflict::Replace });
        assert!(src.join("a (2).txt").exists());
        // Moving in place does nothing.
        go(Op::Move { from, to: src.clone(), conflict: Conflict::Replace });
        assert_eq!(fs::read_to_string(src.join("a.txt")).unwrap(), "new a");
    }

    #[test]
    fn move_merges_and_undoes() {
        let (_dir, src, dst) = setup();
        let a = src.join("a.txt");
        let p = go(Op::Move { from: vec![a.clone()], to: dst.clone(), conflict: Conflict::Skip });
        assert!(!a.exists());
        let Some(Undo::Rename(pairs)) = p.undo() else { panic!() };
        go(Op::Rename(pairs));
        assert!(a.exists() && !dst.join("a.txt").exists());

        fs::create_dir(dst.join("src")).unwrap();
        fs::write(dst.join("src/kept.txt"), "kept").unwrap();
        let p = go(Op::Move { from: vec![src.clone()], to: dst.clone(), conflict: Conflict::Replace });
        assert!(errors(&p).is_empty());
        assert!(!src.exists());
        assert!(dst.join("src/kept.txt").exists() && dst.join("src/sub/b.txt").exists());
    }

    #[test]
    fn a_failed_move_keeps_the_source() {
        let (_dir, src, dst) = setup();
        // `sub` is a file in the target, so `src/sub` can't merge into it.
        fs::create_dir(dst.join("src")).unwrap();
        fs::write(dst.join("src/sub"), "file").unwrap();
        let p = go(Op::Move { from: vec![src.clone()], to: dst.clone(), conflict: Conflict::Replace });
        assert_eq!(errors(&p).len(), 1);
        assert_eq!(fs::read_to_string(src.join("sub/b.txt")).unwrap(), "b");
        assert_eq!(fs::read_to_string(dst.join("src/sub")).unwrap(), "file");
    }

    #[test]
    fn cancelling_leaves_nothing_half_written() {
        let (_dir, src, dst) = setup();
        let p = Progress::default();
        p.cancel.store(true, Ordering::Relaxed);
        run(Op::Copy { from: vec![src], to: dst.clone(), conflict: Conflict::Skip }, &p);
        assert_eq!(fs::read_dir(&dst).unwrap().count(), 0);
    }

    #[test]
    fn renames_swap_and_never_overwrite() {
        let (_dir, src, _) = setup();
        let (a, c) = (src.join("a.txt"), src.join("c.txt"));
        fs::write(&c, "c").unwrap();
        go(Op::Rename(vec![(a.clone(), c.clone()), (c.clone(), a.clone())]));
        assert_eq!(fs::read_to_string(&a).unwrap(), "c");
        assert_eq!(fs::read_to_string(&c).unwrap(), "new a");
        let p = go(Op::Rename(vec![(a.clone(), c.clone())]));
        assert_eq!(errors(&p).len(), 1);
        assert_eq!(fs::read_to_string(&a).unwrap(), "c");
        assert_eq!(fs::read_to_string(&c).unwrap(), "new a");
    }

    #[test]
    fn batch_rename_patterns() {
        let paths: Vec<PathBuf> = (0..10).map(|i| PathBuf::from(format!("IMG {{n}} {i}.JPG"))).collect();
        assert_eq!(batch_names(&paths, "Trip {n}", &Find::Nothing, "", 1)[0], "Trip 01.JPG");
        assert_eq!(batch_names(&paths, "{name}", &Find::new("IMG", false).unwrap(), "Pic", 1)[3], "Pic {n} 3.JPG");
        assert_eq!(batch_names(&paths, "{n}_{ext}{x", &Find::Nothing, "", 5)[9], "14_JPG{x");
        let dates = [PathBuf::from("scan 2026-03-09.pdf")];
        let find = Find::new(r"(\d+)-(\d+)-(\d+)", true).unwrap();
        assert_eq!(batch_names(&dates, "{name}", &find, "$3.$2.$1", 1)[0], "scan 09.03.2026.pdf");
        assert!(Find::new("(", true).is_err());
    }

    #[test]
    fn zip_round_trip() {
        let (_dir, src, dst) = setup();
        let archive = dst.join("out.zip");
        let p = go(Op::Compress { from: vec![src.clone()], archive: archive.clone(), password: None });
        assert!(errors(&p).is_empty());
        let p = go(Op::Extract { archive, to: dst.join("out"), password: None });
        assert!(errors(&p).is_empty(), "{:?}", errors(&p));
        assert_eq!(fs::read_to_string(dst.join("out/src/sub/b.txt")).unwrap(), "b");
    }

    #[test]
    fn unzip_stays_inside_its_folder() {
        let (dir, _, dst) = setup();
        let archive = dir.path().join("evil.zip");
        let mut out = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for name in ["../escaped.txt", "ok/../../escaped2.txt", "fine.txt"] {
            out.start_file(name, options).unwrap();
            out.write_all(b"x").unwrap();
        }
        out.finish().unwrap();
        go(Op::Extract { archive, to: dst.join("evil"), password: None });
        assert!(dst.join("evil/fine.txt").exists());
        assert!(!dst.join("escaped.txt").exists() && !dst.join("escaped2.txt").exists());
        assert!(!dir.path().join("escaped.txt").exists());
    }

    #[test]
    fn windows_names() {
        assert_eq!(name_problem("a:b"), Some("err.name_chars"));
        assert_eq!(name_problem("con.txt"), Some("err.name_reserved"));
        assert_eq!(name_problem("LPT1"), Some("err.name_reserved"));
        assert_eq!(name_problem("dot."), Some("err.name_end"));
        assert_eq!(name_problem(" "), Some("err.name_empty"));
        assert_eq!(name_problem("console.txt"), None);
        assert_eq!(name_problem(".gitignore"), None);
    }
}
