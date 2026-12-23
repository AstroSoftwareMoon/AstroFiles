//! The colored icons of files and folders, drawn from an atlas that
//! `tools/icons.py` makes.

use std::path::{Path, PathBuf};

use eframe::egui::{self, *};

use crate::model::{Entry, Kind};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Folder,
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
    Home,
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
    Drive,
}

const COLUMNS: usize = 8;
const ROWS: usize = 3;

pub struct Icons {
    small: TextureHandle,
    large: TextureHandle,
    pub logo: TextureHandle,
    /// The user's own folders, which have special icons.
    pub places: Vec<(PathBuf, Icon, &'static str)>,
}

pub fn decode(bytes: &[u8]) -> ColorImage {
    let image = image::load_from_memory(bytes).expect("built-in image").to_rgba8();
    ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], &image)
}

impl Icons {
    pub fn new(ctx: &egui::Context) -> Icons {
        let smooth = TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR };
        let load = |name: &str, bytes: &[u8]| ctx.load_texture(name, decode(bytes), smooth);
        let places = [
            (dirs::desktop_dir(), Icon::Desktop, "ui.desktop"),
            (dirs::download_dir(), Icon::Downloads, "ui.downloads"),
            (dirs::document_dir(), Icon::Documents, "ui.documents"),
            (dirs::picture_dir(), Icon::Pictures, "ui.pictures"),
            (dirs::audio_dir(), Icon::Music, "ui.music"),
            (dirs::video_dir(), Icon::Videos, "ui.videos"),
            (dirs::home_dir(), Icon::Home, "ui.user_folder"),
        ];
        Icons {
            small: load("icons-64", include_bytes!("../../assets/icons-64.png")),
            large: load("icons-256", include_bytes!("../../assets/icons-256.png")),
            logo: load("logo", include_bytes!("../../assets/logo.png")),
            places: places.into_iter().filter_map(|(path, i, key)| Some((path?, i, key))).collect(),
        }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, icon: Icon, opacity: f32) {
        let i = icon as usize;
        let cell = vec2(1.0 / COLUMNS as f32, 1.0 / ROWS as f32);
        let min = pos2((i % COLUMNS) as f32 * cell.x, (i / COLUMNS) as f32 * cell.y);
        let pixels = rect.width() * painter.ctx().pixels_per_point();
        let texture = if pixels > 64.0 { &self.large } else { &self.small };
        let tint = Color32::WHITE.gamma_multiply(opacity);
        painter.image(texture.id(), rect, Rect::from_min_size(min, cell), tint);
    }

    pub fn of_path(&self, path: &Path) -> Icon {
        if path.parent().is_none() {
            return Icon::Drive;
        }
        self.places.iter().find(|(p, ..)| p == path).map_or(Icon::Folder, |(_, icon, _)| *icon)
    }

    pub fn of(&self, entry: &Entry) -> Icon {
        if entry.is_dir { self.of_path(&entry.path) } else { Icon::of_kind(entry.kind) }
    }
}

impl Icon {
    pub fn of_kind(kind: Kind) -> Icon {
        match kind {
            Kind::Folder => Icon::Folder,
            Kind::Image => Icon::Image,
            Kind::Video => Icon::Video,
            Kind::Audio => Icon::Audio,
            Kind::Document => Icon::Document,
            Kind::Sheet => Icon::Sheet,
            Kind::Slides => Icon::Slides,
            Kind::Pdf => Icon::Pdf,
            Kind::Code => Icon::Code,
            Kind::Text => Icon::Text,
            Kind::Archive => Icon::Archive,
            Kind::App => Icon::App,
            Kind::Font => Icon::Font,
            Kind::Disk => Icon::Disk,
            Kind::Other => Icon::Other,
        }
    }
}
