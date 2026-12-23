//! Recursive search with a small query language.
//!
//! `report 2026 ext:pdf,docx size:>1mb modified:<7d content:budget`

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use crossbeam_channel::{Receiver, Sender, unbounded};

use crate::model::{Entry, fold};

pub const MAX_RESULTS: usize = 50_000;
const MAX_CONTENT_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    /// Every word has to match the name. A word with `*` or `?` has to match all of it.
    pub words: Vec<String>,
    pub exts: Vec<String>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    /// Modified at most this long ago.
    pub newer: Option<Duration>,
    pub older: Option<Duration>,
    pub content: Option<String>,
    /// Marked with this color, as a position in `TAGS`.
    pub tag: Option<u8>,
}

impl Query {
    pub fn parse(text: &str) -> Query {
        let mut q = Query::default();
        for token in tokens(text) {
            let lower = token.to_lowercase();
            let mut known = true;
            if let Some(v) = lower.strip_prefix("ext:") {
                q.exts.extend(v.split(',').map(|e| e.trim_start_matches('.').to_string()).filter(|e| !e.is_empty()));
            } else if let Some(v) = lower.strip_prefix("size:") {
                match (v.strip_prefix('>').map(parse_size), v.strip_prefix('<').map(parse_size)) {
                    (Some(Some(n)), _) => q.min_size = Some(n),
                    (_, Some(Some(n))) => q.max_size = Some(n),
                    _ => known = false,
                }
            } else if let Some(v) = lower.strip_prefix("modified:") {
                match (v.strip_prefix('<').map(parse_age), v.strip_prefix('>').map(parse_age)) {
                    (Some(Some(d)), _) => q.newer = Some(d),
                    (_, Some(Some(d))) => q.older = Some(d),
                    _ => known = false,
                }
            } else if let Some(v) = lower.strip_prefix("tag:") {
                q.tag = crate::settings::TAGS.iter().position(|t| *t == v).map(|n| n as u8);
                known = q.tag.is_some();
            } else if lower.starts_with("content:") {
                let v = &token["content:".len()..];
                if !v.is_empty() {
                    q.content = Some(v.to_lowercase());
                }
            } else {
                known = false;
            }
            if !known {
                q.words.push(fold(&token));
            }
        }
        q
    }

    pub fn is_empty(&self) -> bool {
        *self == Query::default()
    }

    /// Checks everything except the file's content.
    pub fn matches(&self, entry: &Entry) -> bool {
        self.matches_name(&entry.fold)
            && (self.exts.is_empty() || (!entry.is_dir && self.exts.contains(&entry.ext)))
            && self.min_size.is_none_or(|n| !entry.is_dir && entry.size > n)
            && self.max_size.is_none_or(|n| !entry.is_dir && entry.size < n)
            && self.newer.is_none_or(|d| age(entry).is_some_and(|a| a <= d))
            && self.older.is_none_or(|d| age(entry).is_some_and(|a| a >= d))
            && (self.content.is_none() || !entry.is_dir)
    }

    fn matches_name(&self, name: &str) -> bool {
        self.words.iter().all(|w| if w.contains(['*', '?']) { wildcard(w, name) } else { name.contains(w.as_str()) })
    }

    fn matches_content(&self, entry: &Entry) -> bool {
        let Some(needle) = &self.content else { return true };
        if entry.size > MAX_CONTENT_BYTES {
            return false;
        }
        let mut data = Vec::new();
        let Ok(file) = fs::File::open(&entry.path) else { return false };
        if file.take(MAX_CONTENT_BYTES).read_to_end(&mut data).is_err() {
            return false;
        }
        // A NUL byte near the start means a binary file.
        if data[..data.len().min(8192)].contains(&0) {
            return false;
        }
        String::from_utf8_lossy(&data).to_lowercase().contains(needle.as_str())
    }
}

fn age(entry: &Entry) -> Option<Duration> {
    // A time in the future counts as just now.
    entry.modified.map(|m| SystemTime::now().duration_since(m).unwrap_or_default())
}

/// Splits on spaces outside double quotes, and drops the quotes.
fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn split_number(text: &str) -> Option<(f64, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

fn parse_size(text: &str) -> Option<u64> {
    let (n, unit) = split_number(text)?;
    let scale = match unit {
        "" | "b" => 1u64,
        "k" | "kb" => 1 << 10,
        "m" | "mb" => 1 << 20,
        "g" | "gb" => 1 << 30,
        "t" | "tb" => 1 << 40,
        _ => return None,
    };
    Some((n * scale as f64) as u64)
}

fn parse_age(text: &str) -> Option<Duration> {
    let (n, unit) = split_number(text)?;
    let seconds = match unit {
        "h" => 3600.0,
        "" | "d" => 86400.0,
        "w" => 7.0 * 86400.0,
        "m" => 30.0 * 86400.0,
        "y" => 365.0 * 86400.0,
        _ => return None,
    };
    Duration::try_from_secs_f64(n * seconds).ok()
}

/// `*` matches any run of characters and `?` any one.
fn wildcard(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < t.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && (p[i] == '?' || p[i] == t[j]) {
            i += 1;
            j += 1;
        } else if let Some((si, sj)) = star {
            star = Some((si, sj + 1));
            i = si + 1;
            j = sj + 1;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

/// A search that is running in the background. Dropping it stops it.
pub struct Search {
    pub results: Receiver<Entry>,
    shared: Arc<Shared>,
}

struct Shared {
    query: Query,
    hidden: bool,
    roots: Vec<PathBuf>,
    cancel: AtomicBool,
    done: AtomicBool,
    scanned: AtomicUsize,
    found: AtomicUsize,
}

impl Search {
    /// Looks below each of `roots`, one after the other. One that contains an
    /// earlier one leaves it out, so that nothing is found twice.
    pub fn start(roots: Vec<PathBuf>, query: Query, hidden: bool) -> Search {
        // Written in the same way as the paths that are found.
        let roots: Vec<PathBuf> = roots.iter().map(|r| r.components().collect()).collect();
        let (tx, results) = unbounded();
        let shared = Arc::new(Shared {
            query,
            hidden,
            roots,
            cancel: AtomicBool::new(false),
            done: AtomicBool::new(false),
            scanned: AtomicUsize::new(0),
            found: AtomicUsize::new(0),
        });
        let s = shared.clone();
        std::thread::spawn(move || {
            for root in &s.roots {
                crate::model::scan_pool().scope(|scope| walk(scope, root.clone(), &s, &tx));
            }
            s.done.store(true, Ordering::Release);
        });
        Search { results, shared }
    }

    /// Looks only at `paths`, and not below them.
    pub fn among(paths: Vec<PathBuf>, query: Query) -> Search {
        let (tx, results) = unbounded();
        let shared = Arc::new(Shared {
            query,
            hidden: true,
            roots: Vec::new(),
            cancel: AtomicBool::new(false),
            done: AtomicBool::new(false),
            scanned: AtomicUsize::new(0),
            found: AtomicUsize::new(0),
        });
        let s = shared.clone();
        std::thread::spawn(move || {
            for entry in paths.iter().filter_map(|p| Entry::from_path(p).ok()) {
                if s.cancel.load(Ordering::Relaxed) {
                    return;
                }
                s.scanned.fetch_add(1, Ordering::Relaxed);
                if s.query.matches(&entry) && s.query.matches_content(&entry) {
                    let _ = tx.send(entry);
                }
            }
            s.done.store(true, Ordering::Release);
        });
        Search { results, shared }
    }

    pub fn is_done(&self) -> bool {
        self.shared.done.load(Ordering::Acquire)
    }

    pub fn scanned(&self) -> usize {
        self.shared.scanned.load(Ordering::Relaxed)
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }
}

fn walk<'s>(scope: &rayon::Scope<'s>, dir: PathBuf, shared: &'s Shared, tx: &'s Sender<Entry>) {
    let Ok(entries) = fs::read_dir(&dir) else { return };
    for raw in entries.filter_map(Result::ok) {
        if shared.cancel.load(Ordering::Relaxed) || shared.found.load(Ordering::Relaxed) >= MAX_RESULTS {
            return;
        }
        let Some(entry) = Entry::from_dir_entry(&raw) else { continue };
        if entry.hidden && !shared.hidden {
            continue;
        }
        shared.scanned.fetch_add(1, Ordering::Relaxed);
        // Links aren't followed, so a cycle can't trap the search.
        let is_root = || shared.roots.iter().any(|r| r.as_os_str().eq_ignore_ascii_case(&entry.path));
        if entry.is_dir && !entry.is_link && !is_root() {
            let path = entry.path.clone();
            scope.spawn(move |scope| walk(scope, path, shared, tx));
        }
        if shared.query.matches(&entry) && shared.query.matches_content(&entry) {
            shared.found.fetch_add(1, Ordering::Relaxed);
            if tx.send(entry).is_err() {
                return;
            }
        }
    }
}

/// Runs a search to its end.
pub fn search_all(root: &Path, query: &str) -> Vec<Entry> {
    let search = Search::start(vec![root.to_path_buf()], Query::parse(query), true);
    let mut out: Vec<Entry> = Vec::new();
    while !search.is_done() || !search.results.is_empty() {
        out.extend(search.results.recv_timeout(Duration::from_millis(5)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_filters() {
        let q = Query::parse(r#"Informe "año nuevo" ext:PDF,.docx size:>1.5mb modified:<2w content:Hola"#);
        assert_eq!(q.words, ["informe", "ano nuevo"]);
        assert_eq!(q.exts, ["pdf", "docx"]);
        assert_eq!(q.min_size, Some(1536 * 1024));
        assert_eq!(q.newer, Some(Duration::from_secs(14 * 86400)));
        assert_eq!(q.content.as_deref(), Some("hola"));
        // A malformed filter is searched for as text.
        assert_eq!(Query::parse("size:big").words, ["size:big"]);
        assert!(Query::parse("   ").is_empty());
    }

    #[test]
    fn wildcards() {
        assert!(wildcard("*.txt", "notes.txt"));
        assert!(wildcard("a*b*c", "axxbyyc"));
        assert!(wildcard("?at", "cat"));
        assert!(!wildcard("?at", "at"));
        assert!(!wildcard("*.txt", "notes.txt.bak"));
    }

    #[test]
    fn several_roots_find_everything_once() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("users/me");
        std::fs::create_dir_all(home.join("deep")).unwrap();
        for file in ["users/me/deep/note.txt", "users/note.txt", "note.txt"] {
            std::fs::write(dir.path().join(file), "").unwrap();
        }
        let search = Search::start(vec![home.clone(), dir.path().to_path_buf()], Query::parse("note"), true);
        let found: Vec<PathBuf> = search.results.iter().map(|e| e.path).collect();
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[0], home.join("deep/note.txt"));
    }

    #[test]
    fn finds_nested_files() {
        let dir = tempfile::tempdir().unwrap();
        let deep = dir.path().join("a/b/c");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("Canción.txt"), "hola mundo").unwrap();
        fs::write(deep.join("other.txt"), "nothing").unwrap();
        fs::write(dir.path().join("big.bin"), vec![0u8; 5000]).unwrap();
        let find = |q: &str| search_all(dir.path(), q).into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(find("cancion"), ["Canción.txt"]);
        assert_eq!(find("content:MUNDO"), ["Canción.txt"]);
        assert_eq!(find("size:>4kb"), ["big.bin"]);
        assert_eq!(find("ext:txt").len(), 2);
        assert!(find("missing").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn link_cycles_end() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("loop")).unwrap();
        assert_eq!(search_all(dir.path(), "loop").len(), 1);
    }
}
