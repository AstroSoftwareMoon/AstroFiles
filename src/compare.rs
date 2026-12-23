//! What differs between two folders.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use rayon::prelude::*;

use crate::analyze::{Monitor, Task};

#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    OnlyLeft,
    OnlyRight,
    LeftNewer,
    RightNewer,
    /// They differ, and nothing tells which one is better.
    Unclear,
}

#[derive(Clone, Debug)]
pub struct Diff {
    /// Below both folders. A folder that exists on one side only counts as one.
    pub path: PathBuf,
    pub left: Option<Side>,
    pub right: Option<Side>,
    pub state: State,
}

#[derive(Clone, Debug, Default)]
pub struct Comparison {
    pub left: PathBuf,
    pub right: PathBuf,
    pub diffs: Vec<Diff>,
    pub same: u64,
    /// Folders that couldn't be read, whose content is unknown.
    pub unread: u64,
}

pub fn compare(left: PathBuf, right: PathBuf) -> Task<Comparison> {
    Task::spawn(move |m| run(left, right, m))
}

fn run(left: PathBuf, right: PathBuf, m: &Monitor) -> Comparison {
    let mut out = walk(&left, &right, Path::new(""), m);
    out.diffs.sort_by(|a, b| a.path.cmp(&b.path));
    Comparison { left, right, ..out }
}

fn list(dir: &Path) -> io::Result<BTreeMap<String, (PathBuf, Side)>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        // Windows takes `A` and `a` for the same file.
        let key = if cfg!(windows) { name.to_lowercase() } else { name };
        let size = if meta.is_dir() { 0 } else { meta.len() };
        let side = Side { is_dir: meta.is_dir(), size, modified: meta.modified().ok() };
        out.insert(key, (PathBuf::from(entry.file_name()), side));
    }
    Ok(out)
}

fn walk(left: &Path, right: &Path, relative: &Path, m: &Monitor) -> Comparison {
    let mut out = Comparison::default();
    if m.cancelled() {
        return out;
    }
    let (Ok(mut a), Ok(mut b)) = (list(&left.join(relative)), list(&right.join(relative))) else {
        // Taking it for an empty one would suggest copying everything.
        out.unread = 1;
        return out;
    };
    let mut both = Vec::new();
    for (key, (name, l)) in std::mem::take(&mut a) {
        match b.remove(&key) {
            Some((_, r)) => both.push((relative.join(name), l, r)),
            None => {
                out.diffs.push(Diff { path: relative.join(name), left: Some(l), right: None, state: State::OnlyLeft })
            }
        }
    }
    for (name, r) in b.into_values() {
        out.diffs.push(Diff { path: relative.join(name), left: None, right: Some(r), state: State::OnlyRight });
    }
    let parts: Vec<Comparison> = both
        .into_par_iter()
        .map(|(path, l, r)| {
            if l.is_dir && r.is_dir {
                return walk(left, right, &path, m);
            }
            m.files.fetch_add(1, Ordering::Relaxed);
            let mut part = Comparison::default();
            match state(left, right, &path, &l, &r, m) {
                Some(state) => part.diffs.push(Diff { path, left: Some(l), right: Some(r), state }),
                None => part.same = 1,
            }
            part
        })
        .collect();
    for part in parts {
        out.diffs.extend(part.diffs);
        out.same += part.same;
        out.unread += part.unread;
    }
    out
}

/// `None` if both files are the same.
fn state(left: &Path, right: &Path, path: &Path, l: &Side, r: &Side, m: &Monitor) -> Option<State> {
    if l.is_dir != r.is_dir {
        return Some(State::Unclear);
    }
    let (Some(lt), Some(rt)) = (l.modified, r.modified) else { return Some(State::Unclear) };
    let (newer, apart) = match lt.duration_since(rt) {
        Ok(d) => (State::LeftNewer, d),
        Err(e) => (State::RightNewer, e.duration()),
    };
    // USB drives with FAT keep times only to 2 seconds.
    let same_time = apart <= Duration::from_secs(2);
    if l.size == r.size && (same_time || same_content(&left.join(path), &right.join(path), m)) {
        return None;
    }
    Some(if same_time { State::Unclear } else { newer })
}

fn same_content(a: &Path, b: &Path, m: &Monitor) -> bool {
    let (Ok(mut a), Ok(mut b)) = (fs::File::open(a), fs::File::open(b)) else { return false };
    let (mut one, mut two) = (vec![0u8; 128 * 1024], vec![0u8; 128 * 1024]);
    loop {
        if m.cancelled() {
            return false;
        }
        let (Ok(n), Ok(k)) = (fill(&mut a, &mut one), fill(&mut b, &mut two)) else { return false };
        m.bytes.fetch_add(n as u64, Ordering::Relaxed);
        if one[..n] != two[..k] {
            return false;
        }
        if n == 0 {
            return true;
        }
    }
}

fn fill(file: &mut fs::File, buffer: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buffer.len() {
        match file.read(&mut buffer[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_every_kind_of_difference() {
        let dir = tempfile::tempdir().unwrap();
        let (left, right) = (dir.path().join("l"), dir.path().join("r"));
        let put = |side: &Path, name: &str, text: &str, age: u64| {
            let path = side.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            let time = SystemTime::now() - Duration::from_secs(age);
            fs::File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
        };
        put(&left, "same", "x", 500);
        put(&right, "same", "x", 500);
        put(&left, "sub/touched", "same text", 900);
        put(&right, "sub/touched", "same text", 100);
        put(&left, "sub/edited", "old text", 900);
        put(&right, "sub/edited", "new text", 100);
        put(&left, "sub/longer", "now longer", 100);
        put(&right, "sub/longer", "short", 900);
        put(&left, "unclear", "abc", 100);
        put(&right, "unclear", "abcd", 100);
        put(&left, "new/one", "1", 1);
        put(&left, "new/two", "2", 1);
        put(&right, "extra", "e", 1);
        put(&left, "mixed", "file", 1);
        put(&right, "mixed/file", "x", 1);

        let found = run(left, right, &Monitor::default());
        assert_eq!((found.same, found.unread), (2, 0));
        let states: Vec<(String, State)> =
            found.diffs.iter().map(|d| (d.path.to_string_lossy().replace('\\', "/"), d.state)).collect();
        let expected = [
            ("extra", State::OnlyRight),
            ("mixed", State::Unclear),
            ("new", State::OnlyLeft),
            ("sub/edited", State::RightNewer),
            ("sub/longer", State::LeftNewer),
            ("unclear", State::Unclear),
        ];
        assert_eq!(states, expected.map(|(p, s)| (p.to_string(), s)));
    }
}
