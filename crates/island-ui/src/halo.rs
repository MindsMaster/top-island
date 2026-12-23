use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};

/// 从面板左上角起的宽高
pub const HALO: (u32, u32) = (192, 208);

const SIDE: f32 = 288.0;
const LEFT: f32 = -96.0;
const TOP: f32 = -83.2;
const BLUR: f32 = 48.0;
const SHOWN: f32 = 0.55;
const VIVID: f32 = 1.4;
/// 模糊前先缩到这么多格
const GRAIN: u32 = 36;
const CELL: f32 = SIDE / GRAIN as f32;

type Light = [f32; 4];

fn blend(at: f32, light: impl Fn(u32) -> Light) -> Light {
    let mut sum = [0.0; 4];
    for i in 0..GRAIN {
        let far = (at - (i as f32 + 0.5) * CELL) / BLUR;
        let weight = (-far * far / 2.0).exp() * CELL / (BLUR * std::f32::consts::TAU.sqrt());
        for (sum, part) in sum.iter_mut().zip(light(i)) {
            *sum += part * weight;
        }
    }
    sum
}

pub fn halo(cover: &RgbaImage) -> RgbaImage {
    let small = imageops::resize(cover, GRAIN, GRAIN, FilterType::Triangle);
    let (width, height) = HALO;
    let lines: Vec<Light> = (0..GRAIN)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            blend(x as f32 + 0.5 - LEFT, |i| {
                let [r, g, b, a] = small.get_pixel(i, y).0.map(|v| f32::from(v) / 255.0);
                [r * a, g * a, b * a, a]
            })
        })
        .collect();
    RgbaImage::from_fn(width, height, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - LEFT, y as f32 + 0.5 - TOP);
        let [r, g, b, a] = blend(dy, |i| lines[(i * width + x) as usize]);
        let far = (dx - SIDE / 2.0).hypot(dy - SIDE / 2.0) / (SIDE / 2.0);
        let rgb = [r, g, b].map(|v| v / a.max(f32::EPSILON));
        let gray = 0.213 * rgb[0] + 0.715 * rgb[1] + 0.072 * rgb[2];
        let [r, g, b] = rgb.map(|v| ((gray + (v - gray) * VIVID) * 255.0).round() as u8);
        Rgba([r, g, b, (a * SHOWN * (1.0 - far).max(0.0) * 255.0) as u8])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_fades_out_before_its_edges() {
        let halo = halo(&RgbaImage::from_pixel(368, 368, Rgba([200, 80, 120, 255])));
        let (width, height) = HALO;
        assert_eq!(halo.dimensions(), HALO);
        assert!((0..height).all(|y| halo.get_pixel(width - 1, y)[3] <= 1));
        assert!((0..width).all(|x| halo.get_pixel(x, height - 1)[3] <= 1));
        assert!(halo.get_pixel(48, 60)[3] > 80);
    }

    #[test]
    fn clear_cover_gives_no_light() {
        let halo = halo(&RgbaImage::new(40, 40));
        assert!(halo.pixels().all(|p| p[3] == 0));
    }
}
