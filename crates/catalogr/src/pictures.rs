//! Pictures of drives, scaled down once for each size they are drawn at. The graphics card has no
//! good way to shrink a picture to a sixth of its size, and a small copy also takes less memory.
use std::{collections::HashMap, io::Cursor, path::PathBuf, sync::Arc};

use anyhow::{Context as _, Result};
use gpui_kit::{App, Global, RenderImage};
use image::{DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, RgbaImage, imageops::FilterType};

/// Copies are kept until they take this much memory. A window full of cards needs about 5 MB.
const KEEP: usize = 16 * 1024 * 1024;

/// No picture is drawn larger than this, also on a sharp screen.
const LARGEST: u32 = 640;

#[derive(Default)]
pub struct Pictures {
    /// Where the files are. Their names are hashes.
    folder: PathBuf,
    /// None when the file is missing or isn't a picture.
    scaled: HashMap<(String, u32), Option<Scaled>>,
    clock: u64,
}

struct Scaled {
    image: Arc<RenderImage>,
    used: u64,
}

impl Global for Pictures {}

/// A picture `height` device pixels high, and its width divided by its height.
pub fn picture(hash: &str, height: u32, cx: &mut App) -> Option<(Arc<RenderImage>, f32)> {
    let pictures = cx.global_mut::<Pictures>();
    pictures.clock += 1;
    let used = pictures.clock;
    let key = (hash.to_string(), height);
    if !pictures.scaled.contains_key(&key) {
        // A model's picture is only in the pack until a drive uses it.
        let pack = pictures.folder.parent().map(|library| library.join("models").join(hash));
        let read = std::fs::read(pictures.folder.join(hash)).ok().or_else(|| std::fs::read(pack?).ok()).and_then(|bytes| image::load_from_memory(&bytes).ok());
        let scaled = read.map(|image| Scaled { image: Arc::new(scale(image.into_rgba8(), height)), used });
        pictures.scaled.insert(key.clone(), scaled);
        for old in pictures.forget_oldest(KEEP) {
            cx.drop_image(old, None);
        }
    }
    let scaled = cx.global_mut::<Pictures>().scaled.get_mut(&key)?.as_mut()?;
    scaled.used = used;
    Some((scaled.image.clone(), ratio(&scaled.image)))
}

/// The same for a maker's product picture, without the empty space around the product, so that a
/// card fills its slot.
pub fn prepare_product(bytes: &[u8]) -> Result<Vec<u8>> {
    let image = image::load_from_memory(bytes)?.into_rgba8();
    let solid = image.enumerate_pixels().filter(|(.., p)| p[3] > 16);
    let edges = solid.fold(None, |edges: Option<[u32; 4]>, (x, y, _)| {
        let [left, top, right, bottom] = edges.unwrap_or([x, y, x, y]);
        Some([left.min(x), top.min(y), right.max(x), bottom.max(y)])
    });
    let [left, top, right, bottom] = edges.context("the picture is empty")?;
    let cut = image::imageops::crop_imm(&image, left, top, right - left + 1, bottom - top + 1).to_image();
    let mut png = Cursor::new(vec![]);
    cut.write_to(&mut png, ImageFormat::Png)?;
    prepare(&png.into_inner())
}

/// Turns a photo or a cut-out into the PNG that is kept: upright, and no larger than it is ever drawn.
pub fn prepare(bytes: &[u8]) -> Result<Vec<u8>> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut decoder = reader.into_decoder().ok().context("it isn't a PNG, JPEG or WebP file")?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    if image.width().max(image.height()) > LARGEST {
        image = image.resize(LARGEST, LARGEST, FilterType::Lanczos3);
    }
    let mut png = Cursor::new(vec![]);
    image.write_to(&mut png, ImageFormat::Png)?;
    Ok(png.into_inner())
}

impl Pictures {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder, ..Default::default() }
    }

    /// Looks again for files that weren't there, such as ones that have just arrived from a server.
    pub fn look_again(&mut self) {
        self.scaled.retain(|_, scaled| scaled.is_some());
    }

    fn bytes(&self) -> usize {
        self.scaled.values().flatten().map(|scaled| bytes(&scaled.image)).sum()
    }

    fn forget_oldest(&mut self, keep: usize) -> Vec<Arc<RenderImage>> {
        let mut forgotten = vec![];
        while self.bytes() > keep
            && self.scaled.values().flatten().count() > 1
            && let Some((_, key)) = self.scaled.iter().filter_map(|(key, scaled)| Some((scaled.as_ref()?.used, key.clone()))).min()
        {
            forgotten.extend(self.scaled.remove(&key).flatten().map(|scaled| scaled.image));
        }
        forgotten
    }
}

fn bytes(image: &RenderImage) -> usize {
    let size = image.size(0);
    size.width.0 as usize * size.height.0 as usize * 4
}

fn ratio(image: &RenderImage) -> f32 {
    let size = image.size(0);
    size.width.0 as f32 / size.height.0 as f32
}

fn scale(mut image: RgbaImage, height: u32) -> RenderImage {
    // Multiplied by alpha first, or the clear edge would bleed its colour into the card.
    for p in image.pixels_mut() {
        for c in 0..3 {
            p[c] = (p[c] as u16 * p[3] as u16 / 255) as u8;
        }
    }
    let width = (image.width() * height / image.height()).max(1);
    let mut image = image::imageops::resize(&image, width, height, FilterType::Lanczos3);
    for p in image.pixels_mut() {
        if p[3] > 0 {
            for c in 0..3 {
                p[c] = (p[c] as u16 * 255 / p[3] as u16).min(255) as u8;
            }
        }
        p.0.swap(0, 2); // GPUI wants BGRA
    }
    RenderImage::new(vec![Frame::new(image)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copies_used_longest_ago_go_first() {
        let mut pictures = Pictures::default();
        for (used, height) in [(3, 10), (1, 20), (2, 30)] {
            let image = Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(10, height))]));
            pictures.scaled.insert(("card".into(), height), Some(Scaled { image, used }));
        }
        assert_eq!(pictures.bytes(), 2400);
        assert_eq!(pictures.forget_oldest(1600).len(), 1);
        assert!(!pictures.scaled.contains_key(&("card".into(), 20)));
        assert_eq!(pictures.forget_oldest(0).len(), 1);
        assert!(pictures.scaled.contains_key(&("card".into(), 10)));
    }

    #[test]
    fn the_space_around_a_product_is_cut_off() {
        let mut shot = RgbaImage::new(100, 100);
        for (x, y) in (30..60).flat_map(|x| (10..50).map(move |y| (x, y))) {
            shot.put_pixel(x, y, image::Rgba([200, 10, 10, 255]));
        }
        let mut png = Cursor::new(vec![]);
        shot.write_to(&mut png, ImageFormat::Png).unwrap();
        let cut = image::load_from_memory(&prepare_product(&png.into_inner()).unwrap()).unwrap();
        assert_eq!((cut.width(), cut.height()), (30, 40));
    }

    #[test]
    fn pictures_are_kept_small() {
        let mut jpeg = Cursor::new(vec![]);
        DynamicImage::new_rgb8(1600, 1200).write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
        let ready = image::load_from_memory(&prepare(&jpeg.into_inner()).unwrap()).unwrap();
        assert_eq!((ready.width(), ready.height()), (640, 480));
        assert_eq!(prepare(b"not a picture").unwrap_err().to_string(), "it isn't a PNG, JPEG or WebP file");
    }
}
