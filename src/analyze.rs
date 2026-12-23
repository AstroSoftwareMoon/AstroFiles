//! Disk usage and duplicate files.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::SystemTime;

use crossbeam_channel::{Receiver, bounded, unbounded};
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
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

impl<T: Send + 'static> Task<T> {
    pub fn spawn(work: impl FnOnce(&Monitor) -> T + Send + 'static) -> Task<T> {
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

/// The checksums of one file, all from reading it once.
#[derive(Clone, Debug, PartialEq)]
pub struct Checksums {
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub blake3: String,
}

impl Checksums {
    pub fn all(&self) -> [(&'static str, &str); 4] {
        [("SHA-256", &self.sha256), ("SHA-1", &self.sha1), ("MD5", &self.md5), ("BLAKE3", &self.blake3)]
    }
}

pub fn checksums(path: PathBuf) -> Task<Result<Checksums, String>> {
    Task::spawn(move |m| hash_all(&path, m).map_err(|e| e.to_string()))
}

fn hash_all(path: &Path, m: &Monitor) -> std::io::Result<Checksums> {
    use sha2::Digest;
    let mut file = fs::File::open(path)?;
    let (mut md5, mut sha1, mut sha256) = (md5::Md5::new(), sha1::Sha1::new(), sha2::Sha256::new());
    let mut blake3 = blake3::Hasher::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        if m.cancelled() {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        let data = &buffer[..n];
        // Each on its own core, since MD5 and SHA-1 take much longer.
        rayon::scope(|s| {
            s.spawn(|_| md5.update(data));
            s.spawn(|_| sha1.update(data));
            s.spawn(|_| sha256.update(data));
            blake3.update(data);
        });
        m.bytes.fetch_add(n as u64, Ordering::Relaxed);
    }
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok(Checksums {
        md5: hex(&md5.finalize()),
        sha1: hex(&sha1.finalize()),
        sha256: hex(&sha256.finalize()),
        blake3: blake3.finalize().to_hex().to_string(),
    })
}

/// The sizes of folders, which arrive one by one. Dropping it stops the work.
pub struct FolderSizes {
    pub results: Receiver<(PathBuf, u64)>,
    monitor: Arc<Monitor>,
}

impl FolderSizes {
    pub fn start(dirs: Vec<PathBuf>, wake: impl Fn() + Send + 'static) -> FolderSizes {
        let (tx, results) = unbounded();
        let monitor = Arc::new(Monitor::default());
        let m = monitor.clone();
        std::thread::spawn(move || {
            for dir in dirs {
                let size = crate::model::scan_pool().install(|| total_size(&dir, &m));
                // A size that was cut short would be wrong.
                if m.cancelled() || tx.send((dir, size)).is_err() {
                    return;
                }
                wake();
            }
        });
        FolderSizes { results, monitor }
    }
}

impl Drop for FolderSizes {
    fn drop(&mut self) {
        self.monitor.cancel.store(true, Ordering::Relaxed);
    }
}

fn total_size(dir: &Path, m: &Monitor) -> u64 {
    if m.cancelled() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    let mut size = 0;
    let mut dirs = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            dirs.push(entry.path());
        } else if meta.is_file() {
            size += meta.len();
        }
    }
    size + dirs.par_iter().map(|d| total_size(d, m)).sum::<u64>()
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
    fn folder_sizes_arrive() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/b")).unwrap();
        fs::create_dir(dir.path().join("empty")).unwrap();
        fs::write(dir.path().join("a/b/x"), vec![0; 700]).unwrap();
        fs::write(dir.path().join("a/y"), vec![0; 300]).unwrap();
        let sizes = FolderSizes::start(vec![dir.path().join("a"), dir.path().join("empty")], || {});
        let all: Vec<u64> = sizes.results.iter().map(|r| r.1).collect();
        assert_eq!(all, [1000, 0]);
    }

    #[test]
    fn known_checksums() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc");
        fs::write(&path, "abc").unwrap();
        let sums = hash_all(&path, &Monitor::default()).unwrap();
        assert_eq!(sums.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(sums.sha1, "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(sums.sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sums.blake3, "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85");
        assert!(hash_all(dir.path(), &Monitor::default()).is_err());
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
