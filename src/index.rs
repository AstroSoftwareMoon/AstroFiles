//! "Go to": finds a file or folder by a few letters of its name.
//!
//! The names of the personal folders are kept in memory, next to each other,
//! so that hundreds of thousands can be checked between two key presses.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use rayon::prelude::*;

use crate::model::fold;

const MAX_ITEMS: usize = 400_000;
/// Folders with lots of files that nobody looks for.
const SKIPPED: &[&str] = &[
    "$recycle.bin",
    "__pycache__",
    "appdata",
    "node_modules",
    "program files",
    "program files (x86)",
    "programdata",
    "system volume information",
    "windows",
];

struct Item {
    /// Its folder, or itself for the folders where the search began.
    parent: u32,
    name: u32,
    fold: u32,
    name_len: u16,
    fold_len: u16,
    is_dir: bool,
}

#[derive(Default)]
struct Names {
    text: String,
    folded: String,
    items: Vec<Item>,
}

impl Names {
    fn push(&mut self, parent: Option<u32>, name: &str, is_dir: bool) {
        let folded = fold(name);
        let (Ok(name_len), Ok(fold_len)) = (name.len().try_into(), folded.len().try_into()) else { return };
        let item = Item {
            parent: parent.unwrap_or(self.items.len() as u32),
            name: self.text.len() as u32,
            fold: self.folded.len() as u32,
            name_len,
            fold_len,
            is_dir,
        };
        self.text.push_str(name);
        self.folded.push_str(&folded);
        self.items.push(item);
    }

    fn folded(&self, n: u32) -> &str {
        let item = &self.items[n as usize];
        &self.folded[item.fold as usize..][..item.fold_len as usize]
    }

    fn path(&self, n: u32) -> PathBuf {
        let mut parts = Vec::new();
        let mut at = n;
        loop {
            let item = &self.items[at as usize];
            parts.push(&self.text[item.name as usize..][..item.name_len as usize]);
            if item.parent == at {
                break;
            }
            at = item.parent;
        }
        parts.iter().rev().collect()
    }

    fn ancestors(&self, n: u32) -> impl Iterator<Item = u32> {
        std::iter::successors(Some(n), |&at| Some(self.items[at as usize].parent).filter(|&p| p != at)).skip(1)
    }
}

#[derive(Default)]
struct Shared {
    names: RwLock<Names>,
    done: AtomicBool,
    cancel: AtomicBool,
    len: AtomicUsize,
}

/// Fills in the background. Dropping it stops that.
pub struct Index {
    shared: Arc<Shared>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub path: PathBuf,
    pub is_dir: bool,
    score: f32,
}

impl Hit {
    /// What was typed in full.
    pub fn exact(path: PathBuf) -> Hit {
        Hit { is_dir: path.is_dir(), path, score: f32::MAX }
    }
}

impl Index {
    pub fn start(roots: Vec<PathBuf>) -> Index {
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        std::thread::spawn(move || {
            crate::model::scan_pool().install(|| fill(roots, &s));
            s.done.store(true, Ordering::Release);
        });
        Index { shared }
    }

    pub fn is_done(&self) -> bool {
        self.shared.done.load(Ordering::Acquire)
    }

    pub fn len(&self) -> usize {
        self.shared.len.load(Ordering::Relaxed)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The best matches first. `visited` are folders with how much they are
    /// used, which come before others. Without a query it gives just them.
    pub fn find(&self, query: &str, visited: &[(PathBuf, f32)], max: usize) -> Vec<Hit> {
        let folded = fold(query);
        let words: Vec<&str> = folded.split([' ', '/', '\\']).filter(|w| !w.is_empty()).collect();
        let mut hits: Vec<Hit> = visited
            .iter()
            .filter_map(|(path, use_)| {
                let parts: Vec<String> = path.iter().rev().map(|p| fold(&p.to_string_lossy())).collect();
                let name = parts.first()?;
                let score = score(&words, name, || parts[1..].iter().map(String::as_str))?;
                Some(Hit { path: path.clone(), is_dir: true, score: score + 25.0 + 10.0 * (1.0 + use_).ln() })
            })
            .collect();
        if !words.is_empty() {
            let names = self.shared.names.read().unwrap();
            let mut found: Vec<(f32, u32)> = (0..names.items.len() as u32)
                .into_par_iter()
                .with_min_len(4096)
                .filter_map(|n| {
                    let mut value = score(&words, names.folded(n), || names.ancestors(n).map(|a| names.folded(a)))?;
                    if names.items[n as usize].is_dir {
                        value += 6.0;
                    }
                    // What is near the start is more likely to matter.
                    Some((value - 1.5 * names.ancestors(n).count() as f32, n))
                })
                .collect();
            let better = |a: &(f32, u32), b: &(f32, u32)| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1));
            let wanted = max + hits.len();
            if found.len() > wanted {
                found.select_nth_unstable_by(wanted, better);
                found.truncate(wanted);
            }
            hits.extend(found.into_iter().map(|(score, n)| Hit {
                path: names.path(n),
                is_dir: names.items[n as usize].is_dir,
                score,
            }));
        }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
        let mut seen = HashSet::new();
        hits.retain(|h| seen.insert(h.path.clone()));
        hits.truncate(max);
        hits
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }
}

/// How well `name` matches. Every word has to be in the name or in that of a
/// folder above it, and at least one in the name itself.
fn score<'a, I: Iterator<Item = &'a str>>(words: &[&str], name: &str, above: impl Fn() -> I) -> Option<f32> {
    let mut total = 0.0;
    let mut in_name = words.is_empty();
    for word in words {
        if let Some(points) = word_score(word, name) {
            total += points;
            in_name = true;
        } else if above().any(|a| a.contains(word)) {
            total += 15.0;
        } else {
            return None;
        }
    }
    in_name.then(|| total - (name.len() as f32 * 0.15).min(12.0))
}

fn word_score(word: &str, name: &str) -> Option<f32> {
    if let Some(at) = name.find(word) {
        let whole = at + word.len();
        let starts = at == 0 || !name[..at].ends_with(char::is_alphanumeric);
        let ends = whole == name.len() || !name[whole..].starts_with(char::is_alphanumeric);
        return Some(match (at == 0, starts, ends) {
            _ if word.len() == name.len() => 100.0,
            (true, _, true) => 85.0,
            (true, ..) => 75.0,
            (_, true, true) => 65.0,
            (_, true, _) => 58.0,
            _ => 40.0,
        });
    }
    // The letters in order, such as `anrp` for "annual report".
    if word.len() < 3 {
        return None;
    }
    let mut letters = name.char_indices();
    let mut jumps = 0;
    let mut last = None;
    for wanted in word.chars() {
        let (at, _) = letters.find(|(_, c)| *c == wanted)?;
        if last.is_none() && at != 0 {
            return None;
        }
        // Landing on the start of a word is what one means.
        let starts = at == 0 || !name[..at].ends_with(char::is_alphanumeric);
        if last.is_some_and(|l: usize| at != l + 1) && !starts {
            jumps += 1;
        }
        last = Some(at + wanted.len_utf8() - 1);
    }
    let points = 30.0 - 6.0 * jumps as f32;
    (points > 0.0).then_some(points)
}

/// Goes level by level, so that the limit cuts off the deepest folders.
fn fill(roots: Vec<PathBuf>, shared: &Shared) {
    let mut level: Vec<(u32, PathBuf)> = Vec::new();
    {
        let mut names = shared.names.write().unwrap();
        for root in roots {
            names.push(None, &root.to_string_lossy(), true);
            level.push((names.items.len() as u32 - 1, root));
        }
    }
    let roots: HashSet<PathBuf> = level.iter().map(|l| l.1.clone()).collect();
    while !level.is_empty() {
        let mut next = Vec::new();
        // In parts, so that the first names show up at once.
        for part in level.chunks(2048) {
            if shared.cancel.load(Ordering::Relaxed) {
                return;
            }
            let found: Vec<Vec<(String, bool)>> = part.par_iter().map(|(_, dir)| children(dir)).collect();
            let mut names = shared.names.write().unwrap();
            for ((parent, dir), children) in part.iter().zip(found) {
                for (name, is_dir) in children {
                    if names.items.len() >= MAX_ITEMS {
                        return;
                    }
                    let path = dir.join(&name);
                    if is_dir && roots.contains(&path) {
                        continue;
                    }
                    let before = names.items.len();
                    names.push(Some(*parent), &name, is_dir);
                    if is_dir && names.items.len() > before {
                        next.push((before as u32, path));
                    }
                }
            }
            shared.len.store(names.items.len(), Ordering::Relaxed);
        }
        level = next;
    }
}

fn children(dir: &Path) -> Vec<(String, bool)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            // A name that isn't valid Unicode couldn't be opened later.
            let name = entry.file_name().into_string().ok()?;
            let kind = entry.file_type().ok()?;
            if name.starts_with('.') || (kind.is_dir() && SKIPPED.contains(&name.to_lowercase().as_str())) {
                return None;
            }
            // On Windows this doesn't touch the disk again.
            let hidden = cfg!(windows) && entry.metadata().is_ok_and(|m| crate::platform::is_hidden(&name, &m));
            (!hidden).then_some((name, kind.is_dir()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(index: &Index) {
        while !index.is_done() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn finds_the_likely_ones_first() {
        let dir = tempfile::tempdir().unwrap();
        for d in ["Trabajo/Informes", "Trabajo/node_modules/informe", "Fotos/Canción", ".git/informe"] {
            std::fs::create_dir_all(dir.path().join(d)).unwrap();
        }
        for f in ["Trabajo/Informes/Informe anual 2026.pdf", "Fotos/mi informe.txt", "Fotos/uniforme.png"] {
            std::fs::write(dir.path().join(f), "").unwrap();
        }
        let index = Index::start(vec![dir.path().to_path_buf()]);
        wait(&index);
        let find = |q: &str| -> Vec<String> {
            index
                .find(q, &[], 10)
                .iter()
                .map(|h| h.path.strip_prefix(dir.path()).unwrap().to_string_lossy().replace('\\', "/"))
                .collect()
        };
        assert_eq!(find("informe")[0], "Trabajo/Informes/Informe anual 2026.pdf");
        assert_eq!(find("informe").len(), 3, "not what is hidden or skipped: {:?}", find("informe"));
        assert_eq!(find("cancion"), ["Fotos/Canción"]);
        assert_eq!(find("trabajo anual"), ["Trabajo/Informes/Informe anual 2026.pdf"]);
        assert_eq!(find("fotos/informe"), ["Fotos/mi informe.txt"]);
        assert_eq!(find("ian26"), ["Trabajo/Informes/Informe anual 2026.pdf"], "initials");
        assert!(find("zzz").is_empty());
        assert!(find("").is_empty());
        let visited = [(dir.path().join("Fotos"), 5.0), (dir.path().join("Trabajo/Informes"), 1.0)];
        let paths = |q| index.find(q, &visited, 10).into_iter().map(|h| h.path).collect::<Vec<_>>();
        assert_eq!(paths(""), [dir.path().join("Fotos"), dir.path().join("Trabajo/Informes")]);
        assert_eq!(paths("infor")[0], dir.path().join("Trabajo/Informes"));
        assert_eq!(paths("infor").iter().filter(|p| **p == visited[1].0).count(), 1);
    }

    #[test]
    fn roots_inside_others_count_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/file"), "").unwrap();
        let index = Index::start(vec![dir.path().to_path_buf(), dir.path().join("sub")]);
        wait(&index);
        assert_eq!(index.len(), 3);
        assert_eq!(index.find("file", &[], 9).len(), 1);
    }
}
