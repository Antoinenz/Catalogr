//! Pictures of drives, scaled down once for each size they are drawn at. The graphics card has no
//! good way to shrink a picture to a sixth of its size, and a small copy also takes less memory.
use std::{collections::HashMap, sync::Arc};

use gpui_kit::{App, Global, RenderImage};
use image::{Frame, RgbaImage, imageops::FilterType};

macro_rules! pictures {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../../docs/plan/mockups/cards/", $name, ".png")))),*]
    };
}

static FILES: &[(&str, &[u8])] = pictures![
    "extreme-plus-32",
    "micro-apacer-16",
    "micro-extreme-plus-128",
    "micro-extreme-pro-64",
    "micro-no-brand-8",
    "micro-samsung-64",
    "micro-ultra-32",
    "raspberry-adapter",
    "samsung-adapter",
    "sandisk-256",
    "toshiba-512",
    "transcend-16",
    "transcend-4",
    "ultra-32",
];

/// Copies are kept until they take this much memory. A window full of cards needs about 5 MB.
const KEEP: usize = 16 * 1024 * 1024;

#[derive(Default)]
pub struct Pictures {
    scaled: HashMap<(&'static str, u32), Scaled>,
    clock: u64,
}

struct Scaled {
    image: Arc<RenderImage>,
    used: u64,
}

impl Global for Pictures {}

/// The picture `name`, `height` device pixels high, and its width divided by its height.
pub fn picture(name: &'static str, height: u32, cx: &mut App) -> Option<(Arc<RenderImage>, f32)> {
    let pictures = cx.global_mut::<Pictures>();
    pictures.clock += 1;
    let used = pictures.clock;
    if let Some(scaled) = pictures.scaled.get_mut(&(name, height)) {
        scaled.used = used;
        return Some((scaled.image.clone(), ratio(&scaled.image)));
    }
    let (_, bytes) = FILES.iter().find(|(file, _)| *file == name)?;
    let image = Arc::new(scale(image::load_from_memory(bytes).ok()?.into_rgba8(), height));
    pictures.scaled.insert((name, height), Scaled { image: image.clone(), used });
    for old in pictures.forget_oldest(KEEP) {
        cx.drop_image(old, None);
    }
    let ratio = ratio(&image);
    Some((image, ratio))
}

impl Pictures {
    fn bytes(&self) -> usize {
        self.scaled.values().map(|scaled| bytes(&scaled.image)).sum()
    }

    fn forget_oldest(&mut self, keep: usize) -> Vec<Arc<RenderImage>> {
        let mut forgotten = vec![];
        while self.bytes() > keep
            && self.scaled.len() > 1
            && let Some(key) = self.scaled.iter().min_by_key(|(_, scaled)| scaled.used).map(|(key, _)| *key)
        {
            forgotten.extend(self.scaled.remove(&key).map(|scaled| scaled.image));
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
            pictures.scaled.insert(("card", height), Scaled { image, used });
        }
        assert_eq!(pictures.bytes(), 2400);
        assert_eq!(pictures.forget_oldest(1600).len(), 1);
        assert!(!pictures.scaled.contains_key(&("card", 20)));
        assert_eq!(pictures.forget_oldest(0).len(), 1);
        assert!(pictures.scaled.contains_key(&("card", 10)));
    }
}
