//! Archives: ZIP and 7z in both directions, and reading tar, gz, bz2 and xz.

use std::fs;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use sevenz_rust2 as sevenz;

use crate::ops::{Progress, free_name, name_problem, pump, temp_name, weight};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Format {
    Zip,
    SevenZip,
    /// A tar file, compressed or not.
    Tar(Packing),
    /// One compressed file.
    Single(Packing),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Packing {
    None,
    Gzip,
    Bzip2,
    Xz,
}

fn format(name: &str) -> Option<Format> {
    let name = name.to_lowercase();
    let is = |endings: &[&str]| endings.iter().any(|e| name.ends_with(e));
    Some(if is(&[".zip", ".jar", ".cbz"]) {
        Format::Zip
    } else if is(&[".7z", ".cb7"]) {
        Format::SevenZip
    } else if is(&[".tar", ".cbt"]) {
        Format::Tar(Packing::None)
    } else if is(&[".tar.gz", ".tgz"]) {
        Format::Tar(Packing::Gzip)
    } else if is(&[".tar.bz2", ".tbz2", ".tbz"]) {
        Format::Tar(Packing::Bzip2)
    } else if is(&[".tar.xz", ".txz"]) {
        Format::Tar(Packing::Xz)
    } else if is(&[".gz"]) {
        Format::Single(Packing::Gzip)
    } else if is(&[".bz2"]) {
        Format::Single(Packing::Bzip2)
    } else if is(&[".xz"]) {
        Format::Single(Packing::Xz)
    } else {
        return None;
    })
}

pub fn can_extract(name: &str) -> bool {
    format(name).is_some()
}

/// The archive's name without the endings that make it one.
pub fn stem(name: &str) -> &str {
    let cut = name.rfind('.').filter(|&n| n > 0).map_or(name, |n| &name[..n]);
    if cut.len() > 4 && cut.is_char_boundary(cut.len() - 4) && cut[cut.len() - 4..].eq_ignore_ascii_case(".tar") {
        &cut[..cut.len() - 4]
    } else {
        cut
    }
}

fn unpacker<'a>(reader: impl Read + 'a, packing: Packing) -> Box<dyn Read + 'a> {
    match packing {
        Packing::None => Box::new(reader),
        Packing::Gzip => Box::new(flate2::read::MultiGzDecoder::new(reader)),
        Packing::Bzip2 => Box::new(bzip2::read::MultiBzDecoder::new(reader)),
        Packing::Xz => Box::new(lzma_rust2::XzReader::new(reader, true)),
    }
}

/// Turns the name inside an archive into a path below the target folder.
/// `None` if it could end up anywhere else, or isn't valid on Windows.
fn safe_path(name: &str) -> Option<PathBuf> {
    let name = name.trim_end_matches(['/', '\\']);
    if name.starts_with(['/', '\\']) {
        return None;
    }
    let mut path = PathBuf::new();
    for part in name.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
        // This also refuses `..`, drive letters, and streams such as `a:b`.
        if name_problem(part).is_some() {
            return None;
        }
        path.push(part);
    }
    (!path.as_os_str().is_empty()).then_some(path)
}

enum Item<'a> {
    Dir,
    File(&'a mut dyn Read),
    Link,
}

/// Writes items below `to`.
struct Target<'a> {
    to: &'a Path,
    p: &'a Progress,
    /// Whether the written bytes count as progress.
    counts: bool,
    /// Where the archive was downloaded from, as Windows remembers it.
    origin: Option<Vec<u8>>,
}

impl Target<'_> {
    /// Problems with one item are reported, and only cancelling is an error.
    fn put(&self, name: &str, item: Item, modified: Option<SystemTime>) -> io::Result<()> {
        self.p.check()?;
        let shown = Path::new(name);
        let Some(relative) = safe_path(name) else {
            // The entry for the archive's root folder.
            if !matches!(name, "." | "./" | "") {
                self.p.fail(shown, "unsafe path in the archive");
            }
            return Ok(());
        };
        self.p.enter(&relative);
        let target = self.to.join(relative);
        let result = match item {
            Item::Link => Err(io::Error::other("links aren't extracted")),
            Item::Dir => fs::create_dir_all(&target),
            Item::File(reader) => self.write(&target, reader, modified),
        };
        if let Err(e) = result {
            self.p.check()?;
            if self.p.is_locked() {
                return Err(e);
            }
            self.p.fail(shown, e);
        }
        Ok(())
    }

    fn write(&self, target: &Path, mut reader: &mut dyn Read, modified: Option<SystemTime>) -> io::Result<()> {
        fs::create_dir_all(target.parent().unwrap_or(self.to))?;
        let mut file = fs::File::create_new(target)?;
        let result = if self.counts {
            pump(&mut reader, &mut file, self.p)
        } else {
            pump(&mut reader, &mut file, &Quiet(self.p))
        };
        if result.is_err() {
            // Half a file would look like a good one.
            drop(file);
            let _ = fs::remove_file(target);
            return result;
        }
        if let Some(time) = modified {
            let _ = file.set_modified(time);
        }
        drop(file);
        if let Some(origin) = &self.origin {
            // So that Windows still warns before running what was downloaded.
            let mut stream = target.as_os_str().to_owned();
            stream.push(":Zone.Identifier");
            let _ = fs::write(stream, origin);
        }
        Ok(())
    }
}

/// Where `pump` reports to.
pub trait Report {
    fn add(&self, bytes: u64);
    fn check(&self) -> io::Result<()>;
}

impl Report for Progress {
    fn add(&self, bytes: u64) {
        self.done.fetch_add(bytes, Ordering::Relaxed);
    }

    fn check(&self) -> io::Result<()> {
        Progress::check(self)
    }
}

/// Can be cancelled, but doesn't count.
struct Quiet<'a>(&'a Progress);

impl Report for Quiet<'_> {
    fn add(&self, _: u64) {}

    fn check(&self) -> io::Result<()> {
        self.0.check()
    }
}

/// Counts what is read from the archive itself.
struct Counted<'a, R>(R, &'a Progress);

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.1.check()?;
        let n = self.0.read(buffer)?;
        Report::add(self.1, n as u64);
        Ok(n)
    }
}

/// Extracts `archive` into the new folder `to`. If a password is needed or
/// wrong, `Progress::is_locked` tells, and nothing is left behind.
pub fn extract(archive: &Path, to: &Path, password: Option<&str>, p: &Progress) {
    let name = archive.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let Some(format) = format(&name) else {
        p.fail(archive, "unknown kind of archive");
        return;
    };
    let origin = if cfg!(windows) {
        let mut stream = archive.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        fs::read(stream).ok()
    } else {
        None
    };
    let to = free_name(to);
    let mut made = false;
    let result = (|| {
        let file = fs::File::open(archive)?;
        p.total.store(file.metadata()?.len().max(1), Ordering::Relaxed);
        fs::create_dir_all(&to)?;
        made = true;
        let target = Target { to: &to, p, counts: matches!(format, Format::Zip | Format::SevenZip), origin };
        match format {
            Format::Zip => extract_zip(file, password, &target),
            Format::SevenZip => extract_7z(archive, password, &target),
            Format::Tar(packing) => {
                extract_tar(unpacker(BufReader::with_capacity(1 << 16, Counted(file, p)), packing), &target)
            }
            Format::Single(packing) => {
                let mut reader = unpacker(BufReader::with_capacity(1 << 16, Counted(file, p)), packing);
                target.put(stem(&name), Item::File(&mut reader), None)
            }
        }
    })();
    if p.is_locked() {
        let _ = fs::remove_dir_all(&to);
        return;
    }
    if made {
        p.add_created(to.clone());
    }
    if let Err(e) = result
        && !p.cancelled()
    {
        p.fail(archive, e);
    }
}

fn extract_zip(file: fs::File, password: Option<&str>, target: &Target) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(io::Error::other)?;
    let mut total = 0u64;
    let mut encrypted = false;
    for n in 0..zip.len() {
        if let Ok(file) = zip.by_index_raw(n) {
            total = total.saturating_add(file.size());
            encrypted |= file.encrypted();
        }
    }
    target.p.total.store(total.max(1), Ordering::Relaxed);
    if encrypted && password.is_none() {
        target.p.lock();
        return Ok(());
    }
    for n in 0..zip.len() {
        let file = match password {
            Some(password) if encrypted => zip.by_index_decrypt(n, password.as_bytes()),
            _ => zip.by_index(n),
        };
        let mut file = match file {
            Ok(file) => file,
            Err(zip::result::ZipError::InvalidPassword) => {
                target.p.lock();
                return Ok(());
            }
            Err(e) => {
                target.p.fail(Path::new(&format!("#{}", n + 1)), e);
                continue;
            }
        };
        let name = zip_name(&file);
        let modified = file.last_modified().and_then(|t| NaiveDateTime::try_from(t).ok()).and_then(from_local);
        let item = if file.is_symlink() {
            Item::Link
        } else if file.is_dir() {
            Item::Dir
        } else {
            Item::File(&mut file)
        };
        target.put(&name, item, modified)?;
    }
    Ok(())
}

fn zip_name(file: &zip::read::ZipFile<impl Read>) -> String {
    file.name().map_or_else(|_| String::from_utf8_lossy(file.name_raw()).into_owned(), |n| n.into_owned())
}

fn from_local(time: NaiveDateTime) -> Option<SystemTime> {
    Local.from_local_datetime(&time).earliest().map(SystemTime::from)
}

/// 7z has no reliable sign of a wrong password, other than damaged data.
fn is_password_error(error: &sevenz::Error, given: bool) -> bool {
    use sevenz::Error as E;
    match error {
        E::PasswordRequired | E::MaybeBadPassword(_) => true,
        E::ChecksumVerificationFailed | E::NextHeaderCrcMismatch | E::BadTerminatedHeader(_) => given,
        E::Io(..) | E::Other(_) => given,
        _ => false,
    }
}

fn extract_7z(archive: &Path, password: Option<&str>, target: &Target) -> io::Result<()> {
    let key = password.map_or_else(sevenz::Password::empty, sevenz::Password::from);
    let result = (|| {
        let mut reader = sevenz::ArchiveReader::open(archive, key)?;
        let total: u64 = reader.archive().files.iter().map(|f| f.size).fold(0, u64::saturating_add);
        target.p.total.store(total.max(1), Ordering::Relaxed);
        reader.for_each_entries(|entry, reader| {
            if entry.is_anti_item() {
                return Ok(true);
            }
            let modified = entry.has_last_modified_date.then(|| SystemTime::from(entry.last_modified_date));
            // Reading errors have to reach the library, which knows whether
            // the password may be the reason.
            let mut failed = None;
            let mut watched = Watched { reader: &mut *reader, failed: &mut failed };
            let item = if entry.is_directory() { Item::Dir } else { Item::File(&mut watched) };
            if password.is_some() || !entry.is_directory() {
                let errors = target.p.error_count();
                target.put(entry.name(), item, modified)?;
                if let Some(e) = failed {
                    target.p.truncate_errors(errors);
                    return Err(e.into());
                }
            } else {
                target.put(entry.name(), item, modified)?;
            }
            // The next file starts where this one ends, even if it was skipped.
            io::copy(reader, &mut io::sink())?;
            Ok(true)
        })?;
        Ok(())
    })();
    match result {
        Err(_) if target.p.cancelled() => Ok(()),
        Err(e) if is_password_error(&e, password.is_some()) => {
            target.p.lock();
            Ok(())
        }
        other => other.map_err(io::Error::other),
    }
}

/// Remembers an error, since the one that reads it reports only its text.
struct Watched<'a> {
    reader: &'a mut dyn Read,
    failed: &'a mut Option<io::Error>,
}

impl Read for Watched<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reader.read(buffer).map_err(|e| {
            let copy = io::Error::new(e.kind(), e.to_string());
            *self.failed = Some(e);
            copy
        })
    }
}

fn extract_tar(reader: Box<dyn Read + '_>, target: &Target) -> io::Result<()> {
    let mut tar = tar::Archive::new(reader);
    for entry in tar.entries()? {
        let mut entry = entry?;
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let kind = entry.header().entry_type();
        let modified = entry.header().mtime().ok().map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s));
        let item = if kind.is_dir() {
            Item::Dir
        } else if kind.is_file() || kind.is_contiguous() || kind.is_gnu_sparse() {
            Item::File(&mut entry)
        } else if kind.is_symlink() || kind.is_hard_link() {
            Item::Link
        } else {
            continue;
        };
        target.put(&name, item, modified)?;
    }
    Ok(())
}

/// Names and sizes of the first items, and how many there are if that's known
/// without unpacking everything.
pub fn list(path: &Path, max: usize) -> Option<(Vec<(String, u64)>, usize)> {
    let name = path.file_name()?.to_string_lossy();
    let file = fs::File::open(path).ok()?;
    match format(&name)? {
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(BufReader::new(file)).ok()?;
            let count = zip.len();
            let entries = (0..count.min(max))
                .filter_map(|n| zip.by_index_raw(n).ok().map(|f| (zip_name(&f), f.size())))
                .collect();
            Some((entries, count))
        }
        Format::SevenZip => {
            let archive = sevenz::Archive::open(path).ok()?;
            let name = |f: &sevenz::ArchiveEntry| {
                if f.is_directory() { format!("{}/", f.name()) } else { f.name().to_string() }
            };
            Some((archive.files.iter().take(max).map(|f| (name(f), f.size)).collect(), archive.files.len()))
        }
        // Counting would mean unpacking it, so look only at small ones.
        Format::Tar(packing) if file.metadata().ok()?.len() < 32 << 20 => {
            let mut tar = tar::Archive::new(unpacker(BufReader::new(file), packing));
            let mut entries = Vec::new();
            let mut count = 0;
            for entry in tar.entries().ok()? {
                let Ok(entry) = entry else { break };
                count += 1;
                if entries.len() < max {
                    entries.push((String::from_utf8_lossy(&entry.path_bytes()).into_owned(), entry.size()));
                }
            }
            Some((entries, count))
        }
        _ => None,
    }
}

/// Packs `from` into `archive`: 7z if it's called so, and ZIP otherwise.
pub fn compress(from: &[PathBuf], archive: &Path, password: Option<&str>, p: &Progress) {
    p.total.store(from.iter().map(|f| weight(f, p)).sum::<u64>().max(1), Ordering::Relaxed);
    let temp = temp_name(archive.parent().unwrap_or(archive));
    let seven = archive.extension().is_some_and(|e| e.eq_ignore_ascii_case("7z"));
    let result = (|| {
        if seven { write_7z(from, &temp, password, p) } else { write_zip(from, &temp, password, p) }?;
        let archive = free_name(archive);
        fs::rename(&temp, &archive)?;
        Ok(archive)
    })();
    match result {
        Ok(archive) => p.add_created(archive),
        Err(e) => {
            let e: io::Error = e;
            let _ = fs::remove_file(&temp);
            if !p.cancelled() {
                p.fail(archive, e);
            }
        }
    }
}

/// Every folder and file below `from`, with its name in the archive.
fn collect(from: &[PathBuf], p: &Progress) -> io::Result<Vec<(PathBuf, String, fs::Metadata)>> {
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, String)> = from
        .iter()
        .rev()
        .map(|f| (f.clone(), f.file_name().unwrap_or_default().to_string_lossy().into_owned()))
        .collect();
    while let Some((path, name)) = stack.pop() {
        p.check()?;
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            let mut children = Vec::new();
            for entry in fs::read_dir(&path)? {
                let entry = entry?;
                children.push((entry.path(), format!("{name}/{}", entry.file_name().to_string_lossy())));
            }
            // Popped from the end, so this keeps the order of the names.
            children.sort_by(|a, b| b.1.cmp(&a.1));
            stack.extend(children);
        }
        out.push((path, name, meta));
    }
    Ok(out)
}

fn write_zip(from: &[PathBuf], temp: &Path, password: Option<&str>, p: &Progress) -> io::Result<()> {
    let mut out = zip::ZipWriter::new(BufWriter::new(fs::File::create(temp)?));
    for (path, name, meta) in collect(from, p)? {
        p.enter(&path);
        let time = meta.modified().ok().map(|t| DateTime::<Local>::from(t).naive_local());
        let mut options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(time.and_then(|t| zip::DateTime::try_from(t).ok()).unwrap_or_default())
            .large_file(meta.len() >= u32::MAX as u64);
        Report::add(p, 1);
        if meta.is_dir() {
            out.add_directory(format!("{name}/"), options).map_err(io::Error::other)?;
        } else {
            if let Some(password) = password {
                options = options.with_aes_encryption(zip::AesMode::Aes256, password);
            }
            out.start_file(name, options).map_err(io::Error::other)?;
            pump(&mut fs::File::open(&path)?, &mut out, p)?;
        }
    }
    out.finish().map_err(io::Error::other)?.into_inner().map_err(|e| e.into_error())?.sync_all()
}

/// Opens its file only when it's read, since thousands can't be open at once.
struct Lazy<'a> {
    path: PathBuf,
    file: Option<fs::File>,
    p: &'a Progress,
}

impl Read for Lazy<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.p.check()?;
        let file = match &mut self.file {
            Some(file) => file,
            None => {
                self.p.enter(&self.path);
                self.file.insert(fs::File::open(&self.path)?)
            }
        };
        let n = file.read(buffer)?;
        if n == 0 {
            self.file = None;
            // Leaves it at its end, should it be read again.
            self.path = PathBuf::new();
        }
        Report::add(self.p, n as u64);
        Ok(n)
    }
}

/// Small files share blocks of up to this size, which packs them much better.
const BLOCK: u64 = 64 << 20;

fn write_7z(from: &[PathBuf], temp: &Path, password: Option<&str>, p: &Progress) -> io::Result<()> {
    let mut out = sevenz::ArchiveWriter::create(temp).map_err(io::Error::other)?;
    let packing = sevenz::encoder_options::Lzma2Options::from_level(5);
    match password {
        Some(password) => {
            let key = sevenz::encoder_options::AesEncoderOptions::new(password.into());
            out.set_content_methods(vec![key.into(), packing.into()]);
        }
        None => {
            out.set_content_methods(vec![packing.into()]);
        }
    }
    let mut block: Vec<(PathBuf, sevenz::ArchiveEntry)> = Vec::new();
    let mut size = 0;
    let flush = |out: &mut sevenz::ArchiveWriter<fs::File>, block: &mut Vec<(PathBuf, sevenz::ArchiveEntry)>| {
        let (readers, entries): (Vec<_>, Vec<_>) = std::mem::take(block)
            .into_iter()
            .map(|(path, entry)| (sevenz::SourceReader::new(Lazy { path, file: None, p }), entry))
            .unzip();
        if entries.is_empty() {
            return Ok(());
        }
        out.push_archive_entries(entries, readers).map(drop).map_err(io::Error::other)
    };
    for (path, name, meta) in collect(from, p)? {
        let mut entry = sevenz::ArchiveEntry::from_path(&path, name);
        // Some programs tell folders only by this. The values are Windows' own.
        entry.has_windows_attributes = true;
        entry.windows_attributes = if meta.is_dir() { 0x10 } else { 0x20 };
        Report::add(p, 1);
        if meta.is_dir() || meta.len() == 0 {
            out.push_archive_entry(entry, None::<fs::File>).map_err(io::Error::other)?;
            continue;
        }
        if size + meta.len() > BLOCK {
            flush(&mut out, &mut block)?;
            size = 0;
        }
        size += meta.len();
        block.push((path, entry));
    }
    flush(&mut out, &mut block)?;
    let mut file = out.finish()?;
    file.flush()?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("viaje");
        fs::create_dir_all(src.join("sub/vacía")).unwrap();
        fs::write(src.join("a.txt"), "hola ".repeat(5000)).unwrap();
        fs::write(src.join("empty"), "").unwrap();
        fs::write(src.join("sub/ñandú.bin"), (0..200_000u32).flat_map(u32::to_le_bytes).collect::<Vec<_>>()).unwrap();
        (dir, src)
    }

    fn errors(p: &Progress) -> Vec<String> {
        p.errors.lock().unwrap().clone()
    }

    fn assert_same(src: &Path, out: &Path) {
        for file in ["a.txt", "empty", "sub/ñandú.bin"] {
            assert_eq!(fs::read(src.join(file)).unwrap(), fs::read(out.join(file)).unwrap(), "{file}");
        }
        assert!(out.join("sub/vacía").is_dir());
        let time = |p: &Path| fs::metadata(p.join("a.txt")).unwrap().modified().unwrap();
        let apart = time(src).duration_since(time(out)).unwrap_or_else(|e| e.duration());
        assert!(apart <= Duration::from_secs(2), "{apart:?}");
    }

    #[test]
    fn packs_and_extracts() {
        for (name, password) in [("x.zip", None), ("x.7z", None), ("x.zip", Some("clavé")), ("x.7z", Some("clavé"))] {
            let (dir, src) = tree();
            let archive = dir.path().join(name);
            let p = Progress::default();
            compress(std::slice::from_ref(&src), &archive, password, &p);
            assert!(errors(&p).is_empty(), "{:?}", errors(&p));
            assert_eq!(p.fraction(), 1.0);
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "no temporary file stays");
            let out = dir.path().join("out");
            if password.is_some() {
                for wrong in [None, Some("no")] {
                    let p = Progress::default();
                    extract(&archive, &out, wrong, &p);
                    assert!(p.is_locked(), "{name} {wrong:?}: {:?}", errors(&p));
                    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
                    assert!(!out.exists());
                }
            }
            let p = Progress::default();
            extract(&archive, &out, password, &p);
            assert!(errors(&p).is_empty(), "{:?}", errors(&p));
            assert!(!p.is_locked());
            assert_same(&src, &out.join("viaje"));
        }
    }

    #[test]
    fn many_small_files_in_7z() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("many");
        fs::create_dir(&src).unwrap();
        for n in 0..3000 {
            fs::write(src.join(format!("{n}.txt")), format!("file {n}")).unwrap();
        }
        let p = Progress::default();
        compress(std::slice::from_ref(&src), &dir.path().join("m.7z"), None, &p);
        assert!(errors(&p).is_empty(), "{:?}", errors(&p));
        let p = Progress::default();
        extract(&dir.path().join("m.7z"), &dir.path().join("out"), None, &p);
        assert!(errors(&p).is_empty());
        assert_eq!(fs::read_to_string(dir.path().join("out/many/2999.txt")).unwrap(), "file 2999");
    }

    #[test]
    fn reads_tar_and_single_files() {
        let (dir, src) = tree();
        let mut tar = tar::Builder::new(Vec::new());
        tar.append_dir_all("viaje", &src).unwrap();
        let mut link = tar::Header::new_gnu();
        link.set_entry_type(tar::EntryType::Symlink);
        link.set_size(0);
        tar.append_link(&mut link, "viaje/link", "/etc/passwd").unwrap();
        let tar = tar.into_inner().unwrap();
        let gz = |data: &[u8]| {
            let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            out.write_all(data).unwrap();
            out.finish().unwrap()
        };
        let bz = |data: &[u8]| {
            let mut out = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
            out.write_all(data).unwrap();
            out.finish().unwrap()
        };
        let xz = |data: &[u8]| {
            let mut out = lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(1)).unwrap();
            out.write_all(data).unwrap();
            out.finish().unwrap()
        };
        for (name, data) in
            [("t.tar", tar.clone()), ("t.tar.gz", gz(&tar)), ("t.TBZ2", bz(&tar)), ("t.tar.xz", xz(&tar))]
        {
            let archive = dir.path().join(name);
            fs::write(&archive, data).unwrap();
            let p = Progress::default();
            let out = dir.path().join(format!("out {name}"));
            extract(&archive, &out, None, &p);
            assert_eq!(errors(&p).len(), 1, "only the link: {:?}", errors(&p));
            assert_same(&src, &out.join("viaje"));
            assert!(fs::symlink_metadata(out.join("viaje/link")).is_err());
            assert_eq!(list(&archive, 100).unwrap().1, 7);
        }
        fs::write(dir.path().join("notes.txt.gz"), gz(b"notes")).unwrap();
        let p = Progress::default();
        extract(&dir.path().join("notes.txt.gz"), &dir.path().join("notes"), None, &p);
        assert_eq!(fs::read_to_string(dir.path().join("notes/notes.txt")).unwrap(), "notes");
    }

    #[test]
    fn nothing_gets_out_of_the_folder() {
        for bad in ["../x", "a/../../x", "/x", "\\x", "C:\\x", "C:x", "a/.. /x", "a:stream", "nul", "a\0b", ".."] {
            assert_eq!(safe_path(bad), None, "{bad:?}");
        }
        assert_eq!(safe_path("./a//b\\c/"), Some(PathBuf::from("a").join("b").join("c")));

        let dir = tempfile::tempdir().unwrap();
        let mut zip = zip::ZipWriter::new(fs::File::create(dir.path().join("evil.zip")).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("../evil.txt", options).unwrap();
        zip.write_all(b"x").unwrap();
        zip.start_file("good.txt", options).unwrap();
        zip.finish().unwrap();
        let p = Progress::default();
        extract(&dir.path().join("evil.zip"), &dir.path().join("out"), None, &p);
        assert_eq!(errors(&p).len(), 1);
        assert!(!dir.path().join("evil.txt").exists());
        assert!(dir.path().join("out/good.txt").exists());
    }

    #[test]
    fn a_damaged_archive_is_reported() {
        let (dir, src) = tree();
        for name in ["x.zip", "x.7z"] {
            let archive = dir.path().join(name);
            compress(std::slice::from_ref(&src), &archive, None, &Progress::default());
            let mut data = fs::read(&archive).unwrap();
            let middle = data.len() / 3;
            data[middle..middle + 400].fill(0x55);
            fs::write(&archive, data).unwrap();
            let p = Progress::default();
            extract(&archive, &dir.path().join(format!("out {name}")), None, &p);
            assert!(!errors(&p).is_empty(), "{name}");
            assert!(!p.is_locked(), "{name}");
        }
    }

    #[test]
    fn stems() {
        assert_eq!(stem("a.tar.gz"), "a");
        assert_eq!(stem("a.b.zip"), "a.b");
        assert_eq!(stem("é.tar"), "é");
    }
}
