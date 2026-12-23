//! Converting and resizing pictures.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use image::codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder};
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader, Rgb, RgbImage};
use rayon::prelude::*;

use crate::ops::{Progress, free_name};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Jpeg,
    Png,
    WebP,
}

impl Format {
    pub const ALL: [(Format, &str, &str); 3] =
        [(Format::Jpeg, "JPG", "jpg"), (Format::Png, "PNG", "png"), (Format::WebP, "WebP", "webp")];

    fn ext(self) -> &'static str {
        Self::ALL.iter().find(|f| f.0 == self).map_or("", |f| f.2)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Convert {
    pub format: Format,
    /// The longest side of the result. Smaller pictures keep their size.
    pub max_side: Option<u32>,
    /// 1 to 100, for JPG.
    pub quality: u8,
}

/// Writes each picture next to the original, which stays as it is.
pub fn convert_all(paths: &[PathBuf], options: &Convert, p: &Progress) {
    p.total.store(paths.len() as u64, Ordering::Relaxed);
    crate::model::scan_pool().install(|| {
        paths.par_iter().for_each(|path| {
            if p.cancelled() {
                return;
            }
            p.enter(path);
            match convert(path, options) {
                Ok(made) => p.add_created(made),
                Err(e) => p.fail(path, e),
            }
            p.done.fetch_add(1, Ordering::Relaxed);
        });
    });
}

fn convert(path: &Path, options: &Convert) -> io::Result<PathBuf> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder().map_err(io::Error::other)?;
    let orientation = decoder.orientation().ok();
    let profile = decoder.icc_profile().ok().flatten();
    let mut image = DynamicImage::from_decoder(decoder).map_err(io::Error::other)?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    if let Some(max) = options.max_side.filter(|&m| image.width().max(image.height()) > m) {
        image = image.resize(max, max, FilterType::Lanczos3);
    }
    let mut data = Vec::new();
    match options.format {
        Format::Jpeg => {
            encode(JpegEncoder::new_with_quality(&mut data, options.quality), &flatten(image).into(), profile)
        }
        Format::Png => encode(PngEncoder::new(&mut data), &image, profile),
        Format::WebP => {
            let image = if image.color().has_alpha() { image.to_rgba8().into() } else { image.to_rgb8().into() };
            encode(WebPEncoder::new_lossless(&mut data), &image, profile)
        }
    }
    .map_err(io::Error::other)?;
    let wanted = path.with_extension(options.format.ext());
    loop {
        // Another picture may take the same name at the same time.
        let target = free_name(&wanted);
        match fs::File::create_new(&target) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(&data) {
                    drop(file);
                    let _ = fs::remove_file(&target);
                    return Err(e);
                }
                return Ok(target);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

fn encode(mut encoder: impl ImageEncoder, image: &DynamicImage, profile: Option<Vec<u8>>) -> image::ImageResult<()> {
    if let Some(profile) = profile {
        // Without its color profile, a picture may look different.
        let _ = encoder.set_icc_profile(profile);
    }
    encoder.write_image(image.as_bytes(), image.width(), image.height(), image.color().into())
}

/// JPG has no transparency, so put the picture on white.
fn flatten(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let source = image.to_rgba8();
    RgbImage::from_fn(source.width(), source.height(), |x, y| {
        let [r, g, b, a] = source.get_pixel(x, y).0;
        let over = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32) + 127) / 255) as u8;
        Rgb([over(r), over(g), over(b)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_and_resizes() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        image::RgbaImage::from_pixel(400, 200, image::Rgba([255, 0, 0, 0])).save(&png).unwrap();
        // This would become `a.jpg` too.
        let bmp = dir.path().join("a.bmp");
        RgbImage::from_pixel(50, 80, Rgb([0, 0, 255])).save(&bmp).unwrap();
        for (format, _, ext) in Format::ALL {
            let p = Progress::default();
            let options = Convert { format, max_side: Some(100), quality: 90 };
            convert_all(&[png.clone(), bmp.clone(), dir.path().join("missing.png")], &options, &p);
            assert_eq!(p.errors.lock().unwrap().len(), 1);
            let mut sizes: Vec<_> = p.results().iter().map(|r| image::image_dimensions(r).unwrap()).collect();
            sizes.sort();
            assert_eq!(sizes, [(50, 80), (100, 50)], "{ext}");
        }
        assert_eq!(image::image_dimensions(&png).unwrap(), (400, 200), "the original stays");
        let white = p_first_pixel(dir.path());
        assert!(white.iter().any(|c| c.0.iter().all(|&v| v > 250)), "transparent becomes white");
    }

    fn p_first_pixel(dir: &Path) -> Vec<Rgb<u8>> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
            .map(|p| *image::open(p).unwrap().to_rgb8().get_pixel(0, 0))
            .collect()
    }
}
