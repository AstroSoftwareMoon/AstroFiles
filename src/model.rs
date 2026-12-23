//! Directory entries: reading, classifying, sorting and formatting them.

use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Folder,
    Image,
    Video,
    Audio,
    Document,
    Sheet,
    Slides,
    Pdf,
    Code,
    Text,
    Archive,
    App,
    Font,
    Disk,
    Other,
}

impl Kind {
    pub fn from_ext(ext: &str) -> Kind {
        match ext {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "svg" | "heic" | "avif"
            | "raw" | "psd" | "jfif" => Kind::Image,
            "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "flv" | "m4v" | "mpg" => Kind::Video,
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" | "opus" | "mid" => Kind::Audio,
            "doc" | "docx" | "odt" | "rtf" | "epub" => Kind::Document,
            "xls" | "xlsx" | "ods" | "csv" | "tsv" => Kind::Sheet,
            "ppt" | "pptx" | "odp" | "key" => Kind::Slides,
            "pdf" => Kind::Pdf,
            "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp" | "cs" | "java" | "kt" | "go"
            | "rb" | "php" | "swift" | "lua" | "sh" | "ps1" | "bat" | "cmd" | "html" | "css" | "scss" | "json"
            | "xml" | "yaml" | "yml" | "toml" | "sql" | "vue" | "dart" | "zig" => Kind::Code,
            "txt" | "md" | "log" | "ini" | "cfg" | "conf" | "nfo" => Kind::Text,
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" | "cab" | "jar" => Kind::Archive,
            "exe" | "msi" | "msix" | "appx" | "lnk" | "dll" | "sys" | "com" => Kind::App,
            "ttf" | "otf" | "woff" | "woff2" | "ttc" => Kind::Font,
            "iso" | "img" | "vhd" | "vhdx" | "dmg" => Kind::Disk,
            _ => Kind::Other,
        }
    }

    /// The translation key of this kind's name.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Folder => "kind.folder",
            Kind::Image => "kind.image",
            Kind::Video => "kind.video",
            Kind::Audio => "kind.audio",
            Kind::Document => "kind.document",
            Kind::Sheet => "kind.sheet",
            Kind::Slides => "kind.slides",
            Kind::Pdf => "kind.pdf",
            Kind::Code => "kind.code",
            Kind::Text => "kind.text",
            Kind::Archive => "kind.archive",
            Kind::App => "kind.app",
            Kind::Font => "kind.font",
            Kind::Disk => "kind.disk",
            Kind::Other => "kind.other",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    /// `name` in lower case without accents, for sorting and filtering.
    pub fold: String,
    pub ext: String,
    pub kind: Kind,
    pub is_dir: bool,
    pub is_link: bool,
    pub hidden: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

impl Entry {
    /// On Windows `DirEntry::metadata` costs no extra system call, since the
    /// directory listing already carries it.
    pub fn from_dir_entry(entry: &fs::DirEntry) -> Option<Entry> {
        let meta = entry.metadata().ok()?;
        Some(Self::new(entry.path(), &meta))
    }

    pub fn from_path(path: &Path) -> io::Result<Entry> {
        let meta = fs::symlink_metadata(path)?;
        Ok(Self::new(path.to_path_buf(), &meta))
    }

    fn new(path: PathBuf, meta: &fs::Metadata) -> Entry {
        let is_link = meta.file_type().is_symlink();
        // Follow a link only to learn whether it leads to a folder.
        let target = if is_link { fs::metadata(&path).ok() } else { None };
        let is_dir = target.as_ref().map_or(meta.is_dir(), |t| t.is_dir());
        let size = if is_dir { 0 } else { target.as_ref().map_or(meta.len(), |t| t.len()) };
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let ext = if is_dir { String::new() } else { ext_of(&name) };
        Entry {
            fold: fold(&name),
            kind: if is_dir { Kind::Folder } else { Kind::from_ext(&ext) },
            hidden: crate::platform::is_hidden(&name, meta),
            modified: meta.modified().ok(),
            path,
            name,
            ext,
            is_dir,
            is_link,
            size,
        }
    }
}

pub fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// Lower case without the accents of Latin letters, so "canción" matches "cancion".
pub fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            _ => c,
        })
        .collect()
}

/// Threads for long scans, apart from the global pool, so that listing a folder
/// never waits for a search.
pub fn scan_pool() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| rayon::ThreadPoolBuilder::new().build().expect("can't start threads"))
}

pub fn read_dir(path: &Path) -> io::Result<Vec<Entry>> {
    let raw: Vec<fs::DirEntry> = fs::read_dir(path)?.filter_map(Result::ok).collect();
    if raw.len() < 256 {
        Ok(raw.iter().filter_map(Entry::from_dir_entry).collect())
    } else {
        Ok(raw.par_iter().filter_map(Entry::from_dir_entry).collect())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SortBy {
    Name,
    Modified,
    Kind,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Sort {
    pub by: SortBy,
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Sort { by: SortBy::Name, descending: false }
    }
}

/// Sorts folders before files, then by the chosen column, then by name.
pub fn sort_entries(entries: &mut [Entry], sort: Sort) {
    entries.par_sort_unstable_by(|a, b| {
        let by_name = || natural_cmp(&a.fold, &b.fold).then_with(|| a.name.cmp(&b.name));
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            let order = match sort.by {
                SortBy::Name => by_name(),
                SortBy::Modified => a.modified.cmp(&b.modified),
                SortBy::Kind => (a.kind as u8).cmp(&(b.kind as u8)).then_with(|| a.ext.cmp(&b.ext)),
                SortBy::Size => a.size.cmp(&b.size),
            };
            let order = if sort.descending { order.reverse() } else { order };
            order.then_with(by_name)
        })
    });
}

/// Compares runs of digits by value, so "file2" comes before "file10".
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let run = |s: &[u8], mut k: usize| {
                while k < s.len() && s[k] == b'0' {
                    k += 1;
                }
                let start = k;
                while k < s.len() && s[k].is_ascii_digit() {
                    k += 1;
                }
                (start, k)
            };
            let (a0, a1) = run(a, i);
            let (b0, b1) = run(b, j);
            let order = (a1 - a0).cmp(&(b1 - b0)).then_with(|| a[a0..a1].cmp(&b[b0..b1]));
            if order != Ordering::Equal {
                return order;
            }
            (i, j) = (a1, b1);
        } else {
            if a[i] != b[j] {
                return a[i].cmp(&b[j]);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j)).then_with(|| a.len().cmp(&b.len()))
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    // 1023.95 would print as "1024.0", so move to the next unit before that.
    while value >= 1023.95 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn format_time(time: Option<SystemTime>) -> String {
    let Some(time) = time else { return String::new() };
    chrono::DateTime::<chrono::Local>::from(time).format("%Y-%m-%d  %H:%M").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut names = vec!["file10", "file2", "file1", "file02", "a", "file2b", "file"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["a", "file", "file1", "file2", "file02", "file2b", "file10"]);
        // Longer than any integer type.
        assert_eq!(natural_cmp("99999999999999999999999998", "99999999999999999999999999"), Ordering::Less);
    }

    #[test]
    fn sizes() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(1024 * 1024 - 1), "1.0 MB");
        assert_eq!(format_size(500 * 1024 * 1024), "500 MB");
        assert!(format_size(u64::MAX).ends_with("PB"));
    }

    #[test]
    fn folding_and_extensions() {
        assert_eq!(fold("Canción ÑANDÚ"), "cancion nandu");
        assert_eq!(ext_of("photo.JPG"), "jpg");
        assert_eq!(ext_of(".gitignore"), "");
        assert_eq!(ext_of("trailing."), "");
    }

    #[test]
    fn folders_first_in_both_directions() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("zeta")).unwrap();
        fs::write(dir.path().join("a.txt"), "1").unwrap();
        fs::write(dir.path().join("b.txt"), "22").unwrap();
        let mut entries = read_dir(dir.path()).unwrap();
        let names = |e: &[Entry]| e.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        sort_entries(&mut entries, Sort::default());
        assert_eq!(names(&entries), ["zeta", "a.txt", "b.txt"]);
        sort_entries(&mut entries, Sort { by: SortBy::Size, descending: true });
        assert_eq!(names(&entries), ["zeta", "b.txt", "a.txt"]);
    }
}
