use std::sync::Arc;

use gpui::RenderImage;
use image::imageops::{self, FilterType};
use image::{Frame, RgbaImage};
use island_state::tone::{self, Tone};

use crate::halo::halo;

/// 显示 184 与 28 时都够两倍
const COVER: [u32; 4] = [368, 184, 92, 46];
const AVATAR: u32 = 96;

#[derive(Debug, Clone)]
pub struct Cover {
    /// 从大到小
    sizes: Vec<(u32, Arc<RenderImage>)>,
    pub halo: Arc<RenderImage>,
    pub tone: Tone,
}

impl Cover {
    /// 缩得太多会起锯齿
    pub fn fit(&self, side: f32) -> Arc<RenderImage> {
        let enough = self.sizes.iter().rfind(|(size, _)| *size as f32 >= side);
        enough.unwrap_or(&self.sizes[0]).1.clone()
    }

    pub fn images(self) -> impl Iterator<Item = Arc<RenderImage>> {
        let sizes = self.sizes.into_iter().map(|(_, image)| image);
        sizes.chain([self.halo])
    }
}

#[derive(Debug, Clone)]
pub struct Avatar {
    pub image: Arc<RenderImage>,
    pub blurred: Arc<RenderImage>,
}

fn square(bytes: &[u8], side: u32) -> Option<RgbaImage> {
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let short = image.width().min(image.height());
    let side = side.min(short);
    let (x, y) = ((image.width() - short) / 2, (image.height() - short) / 2);
    let cut = imageops::crop_imm(&image, x, y, short, short).to_image();
    Some(imageops::resize(&cut, side, side, FilterType::Triangle))
}

pub fn upload(mut image: RgbaImage) -> Arc<RenderImage> {
    // GPUI 要 BGRA
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(image)]))
}

pub fn cover(bytes: &[u8]) -> Option<Cover> {
    let image = square(bytes, COVER[0])?;
    let shrink = |side| imageops::resize(&image, side, side, FilterType::Triangle);
    let rest = COVER.into_iter().filter(|side| *side < image.width());
    let sizes = std::iter::once(image.width()).chain(rest);
    Some(Cover {
        sizes: sizes.map(|side| (side, upload(shrink(side)))).collect(),
        halo: upload(halo(&image)),
        tone: tone::cover(shrink(tone::COVER).as_raw()),
    })
}

pub fn avatar(bytes: &[u8]) -> Option<Avatar> {
    let image = square(bytes, AVATAR)?;
    let radius = image.width() as f32 / 32.0 * 6.0;
    Some(Avatar {
        blurred: upload(imageops::fast_blur(&image, radius)),
        image: upload(image),
    })
}
