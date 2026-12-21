//! Pictures of drives, scaled down once for each size they are drawn at. The graphics card has no
//! good way to shrink a picture to a sixth of its size, and a small copy also takes less memory.
use std::{cell::RefCell, collections::HashMap, sync::Arc};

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

#[derive(Default)]
pub struct Pictures {
    scaled: RefCell<HashMap<(&'static str, u32), Arc<RenderImage>>>,
}

impl Global for Pictures {}

/// The picture `name`, `height` device pixels high, and its width divided by its height.
pub fn picture(name: &'static str, height: u32, cx: &App) -> Option<(Arc<RenderImage>, f32)> {
    let pictures = cx.global::<Pictures>();
    if let Some(image) = pictures.scaled.borrow().get(&(name, height)) {
        return Some((image.clone(), ratio(image)));
    }
    let (_, bytes) = FILES.iter().find(|(file, _)| *file == name)?;
    let image = Arc::new(scale(image::load_from_memory(bytes).ok()?.into_rgba8(), height));
    pictures.scaled.borrow_mut().insert((name, height), image.clone());
    let ratio = ratio(&image);
    Some((image, ratio))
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
