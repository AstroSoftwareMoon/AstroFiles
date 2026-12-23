//! Disk usage and duplicate files.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::SystemTime;

use crossbeam_channel::{Receiver, bounded};
use rayon::prelude::*;

/// Work on another thread, whose result can be polled. Dropping it stops the work.
pub struct Task<T> {
    result: Receiver<T>,
    pub monitor: Arc<Monitor>,
}

#[derive(Default)]
pub struct Monitor {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    cancel: AtomicBool,
}

impl Monitor {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

impl<T: Send + 'static> Task<T> {
    fn spawn(work: impl FnOnce(&Monitor) -> T + Send + 'static) -> Task<T> {
        let (tx, result) = bounded(1);
        let monitor = Arc::new(Monitor::default());
        let m = monitor.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::model::scan_pool().install(|| work(&m)));
        });
        Task { result, monitor }
    }

    pub fn poll(&self) -> Option<T> {
        self.result.try_recv().ok()
    }
}

impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.monitor.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub files: u64,
    /// Largest first. Kept only near the root, to bound memory.
    pub children: Vec<Node>,
}

const KEPT_DEPTH: usize = 2;

pub fn disk_usage(root: PathBuf) -> Task<Node> {
    Task::spawn(move |m| measure(&root, true, 0, m))
}

fn measure(path: &Path, is_dir: bool, size: u64, m: &Monitor) -> Node {
    measure_at(path, is_dir, size, 0, m)
}

fn measure_at(path: &Path, is_dir: bool, size: u64, depth: usize, m: &Monitor) -> Node {
    let mut node = Node {
        path: path.to_path_buf(),
        name: path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned()),
        is_dir,
        size,
        files: u64::from(!is_dir),
        children: Vec::new(),
    };
    if !is_dir {
        m.files.fetch_add(1, Ordering::Relaxed);
        m.bytes.fetch_add(size, Ordering::Relaxed);
        return node;
    }
    if m.cancelled() {
        return node;
    }
    let Ok(entries) = fs::read_dir(path) else { return node };
    let entries: Vec<_> = entries
        .filter_map(Result::ok)
        .filter_map(|e| Some((e.path(), e.metadata().ok()?)))
        .filter(|(_, meta)| !meta.file_type().is_symlink())
        .collect();
    let mut children: Vec<Node> = entries
        .par_iter()
        .map(|(path, meta)| {
            let size = if meta.is_dir() { 0 } else { meta.len() };
            measure_at(path, meta.is_dir(), size, depth + 1, m)
        })
        .collect();
    node.size = children.iter().map(|c| c.size).sum();
    node.files = children.iter().map(|c| c.files).sum();
    if depth < KEPT_DEPTH {
        children.sort_unstable_by_key(|c| std::cmp::Reverse(c.size));
        children.truncate(400);
        node.children = children;
    }
    node
}

/// Lays out `sizes`, largest first, as rectangles `[x, y, w, h]` that fill `area`
/// and are as square as possible (Bruls, Huizing and van Wijk, 2000).
pub fn treemap(sizes: &[u64], area: [f32; 4]) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity(sizes.len());
    let total: f64 = sizes.iter().map(|&s| s as f64).sum();
    let [mut x, mut y, mut w, mut h] = area.map(f64::from);
    if total <= 0.0 || w <= 0.0 || h <= 0.0 {
        return vec![[area[0], area[1], 0.0, 0.0]; sizes.len()];
    }
    let scale = w * h / total;
    let areas: Vec<f64> = sizes.iter().map(|&s| s as f64 * scale).collect();
    let worst = |row: &[f64], sum: f64, side: f64| {
        let (max, min) = (row[0], row[row.len() - 1]);
        if min <= 0.0 {
            return f64::INFINITY;
        }
        (side * side * max / (sum * sum)).max(sum * sum / (side * side * min))
    };
    let mut start = 0;
    while start < areas.len() {
        let side = w.min(h);
        let mut end = start + 1;
        let mut sum = areas[start];
        while end < areas.len()
            && worst(&areas[start..=end], sum + areas[end], side) <= worst(&areas[start..end], sum, side)
        {
            sum += areas[end];
            end += 1;
        }
        let thick = if side > 0.0 { sum / side } else { 0.0 };
        let mut offset = 0.0;
        for &a in &areas[start..end] {
            let long = if sum > 0.0 { a / sum * side } else { 0.0 };
            out.push(if w >= h {
                [x, y + offset, thick, long].map(|v| v as f32)
            } else {
                [x + offset, y, long, thick].map(|v| v as f32)
            });
            offset += long;
        }
        if w >= h {
            x += thick;
            w = (w - thick).max(0.0);
        } else {
            y += thick;
            h = (h - thick).max(0.0);
        }
        start = end;
    }
    out
}

#[derive(Clone, Debug)]
pub struct Duplicates {
    pub size: u64,
    /// Oldest first.
    pub paths: Vec<(PathBuf, Option<SystemTime>)>,
}

impl Duplicates {
    pub fn wasted(&self) -> u64 {
        self.size * (self.paths.len() as u64 - 1)
    }
}

/// Files with the same content, by the most wasted space. Compares sizes, then
/// the first 16 KiB, then whole files, so most files are never read.
pub fn duplicates(root: PathBuf) -> Task<Vec<Duplicates>> {
    Task::spawn(move |m| find_duplicates(&root, m))
}

type Found = (PathBuf, u64, Option<SystemTime>);

fn find_duplicates(root: &Path, m: &Monitor) -> Vec<Duplicates> {
    let mut by_size: HashMap<u64, Vec<Found>> = HashMap::new();
    for file in list_files(root, m) {
        by_size.entry(file.1).or_default().push(file);
    }
    let mut groups: Vec<Duplicates> = by_size
        .into_par_iter()
        .filter(|(_, files)| files.len() > 1)
        .flat_map_iter(|(size, files)| {
            let mut same = group_by_hash(files, Some(16 * 1024), m);
            if size > 16 * 1024 {
                same = same.into_iter().flat_map(|g| group_by_hash(g, None, m)).collect();
            }
            same.into_iter().map(move |mut group| {
                group.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
                Duplicates { size, paths: group.into_iter().map(|(p, _, t)| (p, t)).collect() }
            })
        })
        .collect();
    if m.cancelled() {
        return Vec::new();
    }
    groups.sort_by(|a, b| b.wasted().cmp(&a.wasted()).then_with(|| a.paths[0].0.cmp(&b.paths[0].0)));
    groups
}

fn list_files(dir: &Path, m: &Monitor) -> Vec<Found> {
    if m.cancelled() {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries
        .par_iter()
        .flat_map_iter(|entry| {
            let Ok(meta) = entry.metadata() else { return Vec::new() };
            if meta.is_dir() {
                list_files(&entry.path(), m)
            } else if meta.is_file() && meta.len() > 0 {
                m.files.fetch_add(1, Ordering::Relaxed);
                vec![(entry.path(), meta.len(), meta.modified().ok())]
            } else {
                Vec::new()
            }
        })
        .collect()
}

fn group_by_hash(files: Vec<Found>, limit: Option<u64>, m: &Monitor) -> Vec<Vec<Found>> {
    let mut groups: HashMap<blake3::Hash, Vec<Found>> = HashMap::new();
    for file in files {
        // A file that can't be read is never reported as a duplicate.
        if let Some(hash) = hash_file(&file.0, limit, m) {
            groups.entry(hash).or_default().push(file);
        }
    }
    groups.into_values().filter(|g| g.len() > 1).collect()
}

fn hash_file(path: &Path, limit: Option<u64>, m: &Monitor) -> Option<blake3::Hash> {
    let mut file = fs::File::open(path).ok()?.take(limit.unwrap_or(u64::MAX));
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; 128 * 1024];
    loop {
        if m.cancelled() {
            return None;
        }
        match file.read(&mut buffer).ok()? {
            0 => return Some(hasher.finalize()),
            n => {
                hasher.update(&buffer[..n]);
                m.bytes.fetch_add(n as u64, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_adds_up() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/b/c/d")).unwrap();
        fs::write(dir.path().join("a/b/c/d/deep"), vec![0; 700]).unwrap();
        fs::write(dir.path().join("a/one"), vec![0; 200]).unwrap();
        fs::write(dir.path().join("two"), vec![0; 100]).unwrap();
        let node = measure(dir.path(), true, 0, &Monitor::default());
        assert_eq!((node.size, node.files), (1000, 3));
        assert_eq!(node.children[0].name, "a");
        assert_eq!(node.children[0].size, 900);
    }

    #[test]
    fn treemap_fills_the_area() {
        let sizes = [600, 600, 400, 300, 200, 200, 100, 0];
        let rects = treemap(&sizes, [10.0, 20.0, 600.0, 400.0]);
        assert_eq!(rects.len(), sizes.len());
        for (r, &s) in rects.iter().zip(&sizes) {
            assert!((r[2] * r[3] - s as f32 * 100.0).abs() < 1.0, "{r:?} for {s}");
            assert!(r[0] >= 9.9 && r[1] >= 19.9 && r[0] + r[2] <= 610.1 && r[1] + r[3] <= 420.1);
        }
        assert_eq!(treemap(&[0, 0], [0.0, 0.0, 5.0, 5.0]).len(), 2);
        assert!(treemap(&[], [0.0, 0.0, 5.0, 5.0]).is_empty());
    }

    #[test]
    fn duplicates_need_equal_content() {
        let dir = tempfile::tempdir().unwrap();
        let mut big = vec![7u8; 50_000];
        fs::write(dir.path().join("a"), &big).unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/b"), &big).unwrap();
        // The same size and start, but another end.
        *big.last_mut().unwrap() = 8;
        fs::write(dir.path().join("c"), &big).unwrap();
        fs::write(dir.path().join("empty1"), "").unwrap();
        fs::write(dir.path().join("empty2"), "").unwrap();
        let groups = find_duplicates(dir.path(), &Monitor::default());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].paths.len(), 2);
        assert_eq!(groups[0].wasted(), 50_000);
    }
}
