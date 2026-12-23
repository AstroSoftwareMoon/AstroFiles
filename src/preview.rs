//! Thumbnails and previews, decoded on background threads.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::{DynamicImage, ImageDecoder, ImageReader};

use crate::archive;
use crate::model::{Entry, Kind};

const TEXT_BYTES: u64 = 64 * 1024;
const MAX_TEXTURES: usize = 500;

/// The size of a preview that fills the window.
pub const LARGE: u32 = 2560;

/// Images that this program reads by itself.
pub fn is_image(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "jfif" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff")
}

/// Files with an icon of their own.
fn has_icon(ext: &str) -> bool {
    matches!(ext, "exe" | "lnk" | "url" | "scr" | "appref-ms")
}

/// Whether to ask for a picture. Windows can make them for many files, which
/// depends on the programs that are installed.
fn can_thumbnail(entry: &Entry) -> bool {
    if entry.is_dir {
        return false;
    }
    is_image(&entry.ext)
        || cfg!(windows)
            && (has_icon(&entry.ext)
                || matches!(
                    entry.kind,
                    Kind::Image | Kind::Video | Kind::Audio | Kind::Pdf | Kind::Document | Kind::Sheet | Kind::Slides
                ))
}

/// A picture of any file that has one. The size is that of the original image,
/// or zero if that isn't known.
fn picture(path: &Path, max: u32) -> Option<Thumbnail> {
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if is_image(&ext)
        && let Some(image) = load_image(path, max)
    {
        return Some(image);
    }
    let (size, pixels) = crate::platform::thumbnail(path, max, has_icon(&ext))?;
    Some((ColorImage::from_rgba_premultiplied(size, &pixels), [0, 0]))
}

/// Decodes an image, turned upright, no larger than `max` on either side.
/// Returns its original size too.
pub fn load_image(path: &Path, max: u32) -> Option<(ColorImage, [u32; 2])> {
    // The default limits refuse images that would need more than 512 MiB.
    let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    let size = [image.width(), image.height()];
    if image.width() > max || image.height() > max {
        image = image.thumbnail(max, max);
    }
    let rgba = image.to_rgba8();
    let shape = [rgba.width() as usize, rgba.height() as usize];
    Some((ColorImage::from_rgba_unmultiplied(shape, &rgba), size))
}

type Key = (PathBuf, Option<SystemTime>, u32);

struct Slot {
    /// `None` while loading or if the image can't be read.
    image: Option<(TextureHandle, [u32; 2])>,
    used: u64,
}

/// A small picture and the size of the original.
type Thumbnail = (ColorImage, [u32; 2]);

/// A cache of textures that loads missing ones in the background.
pub struct Thumbnails {
    slots: HashMap<Key, Slot>,
    /// Loaded from the end, so what was asked for last comes first.
    queue: Arc<Mutex<Vec<Key>>>,
    wake: Sender<()>,
    done: Receiver<(Key, Option<Thumbnail>)>,
    frame: u64,
}

impl Thumbnails {
    pub fn new(ctx: &Context) -> Thumbnails {
        let queue: Arc<Mutex<Vec<Key>>> = Arc::default();
        let (wake, jobs) = unbounded::<()>();
        let (tx, done) = unbounded();
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().div_ceil(2).clamp(2, 6));
        for _ in 0..threads {
            let (queue, jobs, tx, ctx) = (queue.clone(), jobs.clone(), tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                while jobs.recv().is_ok() {
                    let Some(key) = queue.lock().unwrap().pop() else { continue };
                    let image = picture(&key.0, key.2);
                    if tx.send((key, image)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Thumbnails { slots: HashMap::new(), queue, wake, done, frame: 0 }
    }

    /// Call once a frame.
    pub fn update(&mut self, ctx: &Context) {
        self.frame += 1;
        while let Ok((key, image)) = self.done.try_recv() {
            if let Some(slot) = self.slots.get_mut(&key) {
                slot.image = image.map(|(i, size)| (ctx.load_texture("thumbnail", i, TextureOptions::LINEAR), size));
            }
        }
        // A large one takes as much memory as a hundred small ones.
        if self.slots.keys().filter(|k| k.2 > 1024).count() > 4 {
            let frame = self.frame;
            self.slots.retain(|k, s| k.2 <= 1024 || s.used + 2 >= frame);
        }
        if self.slots.len() > MAX_TEXTURES {
            // Drop what hasn't been on screen for a while, and forget its request.
            let frame = self.frame;
            self.slots.retain(|_, s| s.used + 2 >= frame);
            self.queue.lock().unwrap().retain(|k| self.slots.contains_key(k));
        }
    }

    pub fn get(&mut self, entry: &Entry, max: u32) -> Option<(TextureHandle, [u32; 2])> {
        if !can_thumbnail(entry) {
            return None;
        }
        let frame = self.frame;
        let key = (entry.path.clone(), entry.modified, max);
        let slot = self.slots.entry(key).or_insert_with_key(|key| {
            self.queue.lock().unwrap().push(key.clone());
            let _ = self.wake.send(());
            Slot { image: None, used: frame }
        });
        slot.used = frame;
        slot.image.clone()
    }
}

pub enum Preview {
    Text {
        text: String,
        ext: String,
    },
    /// Names and sizes of an archive's entries, and how many there are.
    Archive(Vec<(String, u64)>, usize),
    Folder {
        folders: usize,
        files: usize,
    },
    None,
}

pub fn load_preview(entry: &Entry) -> Preview {
    if entry.is_dir {
        let mut counts = (0, 0);
        for e in fs::read_dir(&entry.path).into_iter().flatten().filter_map(Result::ok) {
            if e.file_type().is_ok_and(|t| t.is_dir()) { counts.0 += 1 } else { counts.1 += 1 }
        }
        return Preview::Folder { folders: counts.0, files: counts.1 };
    }
    if archive::can_extract(&entry.name) {
        return archive::list(&entry.path, 300).map_or(Preview::None, |(names, count)| Preview::Archive(names, count));
    }
    if matches!(
        entry.kind,
        Kind::Image | Kind::Video | Kind::Audio | Kind::Pdf | Kind::App | Kind::Archive | Kind::Font | Kind::Disk
    ) && entry.ext != "svg"
    {
        return Preview::None;
    }
    match read_text(&entry.path) {
        Some(text) => Preview::Text { text, ext: entry.ext.clone() },
        None => Preview::None,
    }
}

/// The start of a text file, or `None` if it's binary.
pub fn read_text(path: &Path) -> Option<String> {
    let mut data = Vec::new();
    fs::File::open(path).ok()?.take(TEXT_BYTES).read_to_end(&mut data).ok()?;
    let utf16 = |data: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = data[2..].as_chunks().0.iter().map(|c| read(*c)).collect();
        String::from_utf16_lossy(&units)
    };
    let text = match data.as_slice() {
        [0xff, 0xfe, ..] => utf16(&data, u16::from_le_bytes),
        [0xfe, 0xff, ..] => utf16(&data, u16::from_be_bytes),
        _ if data.contains(&0) => return None,
        _ => match std::str::from_utf8(&data) {
            Ok(text) => text.trim_start_matches('\u{feff}').to_string(),
            // The read may have stopped inside a character.
            Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&data[..e.valid_up_to()]).into_owned(),
            // Most likely an old file in a Western encoding.
            Err(_) => data.iter().map(|&b| b as char).collect(),
        },
    };
    Some(text.replace('\t', "    "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_encodings() {
        let dir = tempfile::tempdir().unwrap();
        let read = |bytes: &[u8]| {
            let path = dir.path().join("f");
            fs::write(&path, bytes).unwrap();
            read_text(&path)
        };
        assert_eq!(read("año".as_bytes()).unwrap(), "año");
        assert_eq!(read(b"a\xf1o").unwrap(), "año");
        assert_eq!(read(b"\xff\xfeh\0i\0").unwrap(), "hi");
        assert_eq!(read(b"\xef\xbb\xbfhi").unwrap(), "hi");
        assert_eq!(read(b"\x7fELF\0\0"), None);
        assert_eq!(read(b"").unwrap(), "");
    }

    #[test]
    fn images_are_scaled() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i.png");
        image::RgbImage::new(400, 200).save(&path).unwrap();
        let (image, size) = load_image(&path, 100).unwrap();
        assert_eq!((image.resolution(), size), ([100, 50], [400, 200]));
        fs::write(&path, "broken").unwrap();
        assert!(load_image(&path, 100).is_none());
    }
}
