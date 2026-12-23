use island_agents::hub::Phase;

use crate::weather::Kind;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    pub h: f64,
    pub c: f64,
    pub l: f64,
}

const fn tone(h: f64, c: f64) -> Tone {
    Tone { h, c, l: 0.8 }
}

pub const NEUTRAL: Tone = tone(0.0, 0.0);
pub const WORKING: Tone = tone(245.0, 0.13);
pub const WAITING: Tone = Tone {
    h: 55.0,
    c: 0.17,
    l: 0.78,
};
pub const DONE: Tone = tone(152.0, 0.15);
pub const TIMER: Tone = Tone {
    h: 90.0,
    c: 0.17,
    l: 0.87,
};

pub fn phase(phase: Phase) -> Tone {
    match phase {
        Phase::Working => WORKING,
        Phase::Waiting => WAITING,
        Phase::Idle => DONE,
    }
}

pub fn sky(kind: Option<Kind>, night: bool) -> Tone {
    let (day, dark) = match kind.unwrap_or(Kind::Cloudy) {
        Kind::Clear => (tone(235.0, 0.13), tone(270.0, 0.09)),
        Kind::Partly => (tone(238.0, 0.1), tone(266.0, 0.07)),
        Kind::Cloudy => (tone(245.0, 0.035), tone(262.0, 0.035)),
        Kind::Fog => (tone(220.0, 0.02), tone(250.0, 0.02)),
        Kind::Rain => (tone(235.0, 0.07), tone(250.0, 0.06)),
        Kind::RainHeavy => (tone(238.0, 0.08), tone(252.0, 0.07)),
        Kind::Snow => (tone(228.0, 0.065), tone(252.0, 0.06)),
        Kind::Thunder => (tone(285.0, 0.08), tone(285.0, 0.08)),
    };
    if night {
        dark
    } else {
        day
    }
}

/// 颜色均为 0xRRGGBB
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skin {
    pub tint: u32,
    pub vivid: u32,
    pub on_vivid: u32,
}

pub fn skin(tone: Tone, light: bool) -> Skin {
    let Tone { h, c, l } = tone;
    if c == 0.0 {
        let (plain, on_vivid) = if light {
            (0x161616, 0xffffff)
        } else {
            (0xf4f4f4, 0x000000)
        };
        return Skin {
            tint: plain,
            vivid: plain,
            on_vivid,
        };
    }
    let vivid = rgb(l, c, h);
    Skin {
        tint: if light {
            solve(4.7, 0xffffff, c, h, false)
        } else {
            vivid
        },
        vivid,
        on_vivid: 0x000000,
    }
}

fn gamma(v: f64) -> f64 {
    if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn linear(v: u8) -> f64 {
    let v = f64::from(v) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn to_linear(l: f64, c: f64, h: f64) -> [f64; 3] {
    let (sin, cos) = h.to_radians().sin_cos();
    let (a, b) = (c * cos, c * sin);
    let x = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let y = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let z = (l - 0.0894841775 * a - 1.291485548 * b).powi(3);
    [
        4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z,
        -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z,
        -0.0041960863 * x - 0.7034186147 * y + 1.707614701 * z,
    ]
}

/// 依次为 OKLCH 的 l c h
pub fn lch([r, g, b]: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = [linear(r), linear(g), linear(b)];
    let x = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let y = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let z = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let a = 1.9779984951 * x - 2.428592205 * y + 0.4505937099 * z;
    let b = 0.0259040371 * x + 0.7827717662 * y - 0.808675766 * z;
    [
        0.2104542553 * x + 0.793617785 * y - 0.0040720468 * z,
        a.hypot(b),
        b.atan2(a).to_degrees().rem_euclid(360.0),
    ]
}

/// 超出 sRGB 时只降浓度
pub fn rgb(l: f64, c: f64, h: f64) -> u32 {
    let inside = |c| {
        to_linear(l, c, h)
            .iter()
            .all(|v| (-0.0005..=1.0005).contains(v))
    };
    let (mut lo, mut hi) = if inside(c) { (c, c) } else { (0.0, c) };
    for _ in 0..14 {
        let mid = (lo + hi) / 2.0;
        if inside(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    to_linear(l, lo, h).iter().fold(0, |out, v| {
        out << 8 | (gamma(v.clamp(0.0, 1.0)) * 255.0).round() as u32
    })
}

fn luminance(color: u32) -> f64 {
    let [_, r, g, b] = color.to_be_bytes();
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

pub fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn solve(target: f64, against: u32, c: f64, h: f64, up: bool) -> u32 {
    let base = luminance(against);
    (0..=200)
        .map(|i| f64::from(i) / 200.0)
        .map(|l| rgb(if up { l } else { 1.0 - l }, c, h))
        .find(|x| (luminance(*x) > base) == up && contrast(*x, against) >= target)
        .unwrap_or(if up { 0xffffff } else { 0x000000 })
}

/// 封面先缩到此边长再取色
pub const COVER: u32 = 24;

pub fn cover(rgba: &[u8]) -> Tone {
    #[derive(Clone, Copy, Default)]
    struct Bin {
        w: f64,
        x: f64,
        y: f64,
        c: f64,
    }
    let mut bins = [Bin::default(); 18];
    for px in rgba.as_chunks::<4>().0 {
        let [r, g, b, a] = *px;
        let [l, c, h] = lch([r, g, b]);
        if a == 0 || c < 0.03 || !(0.12..=0.97).contains(&l) {
            continue;
        }
        let bin = &mut bins[(h / 20.0) as usize % 18];
        let w = c * (1.0 - (l - 0.6).abs());
        let (sin, cos) = h.to_radians().sin_cos();
        bin.w += w;
        bin.c += w * c;
        bin.x += w * cos;
        bin.y += w * sin;
    }
    let best = bins
        .into_iter()
        .reduce(|a, b| if b.w > a.w { b } else { a })
        .filter(|best| best.w > 0.0);
    match best {
        Some(best) => tone(
            best.y.atan2(best.x).to_degrees().rem_euclid(360.0),
            (best.c / best.w).clamp(0.08, 0.16),
        ),
        None => NEUTRAL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 期望值由旧版前端算出

    #[test]
    fn skins_match_old_frontend() {
        for (tone, dark, light) in [
            (WORKING, 0x80c5ff, 0x1777b8),
            (WAITING, 0xff9b51, 0xb25b00),
            (DONE, 0x69d98d, 0x008542),
            (TIMER, 0xffce2c, 0x8d6f00),
        ] {
            let skin_of = |tint| Skin {
                tint,
                vivid: dark,
                on_vivid: 0x000000,
            };
            assert_eq!(skin(tone, false), skin_of(dark));
            assert_eq!(skin(tone, true), skin_of(light));
        }
        assert_eq!(skin(NEUTRAL, false).vivid, 0xf4f4f4);
        assert_eq!(skin(NEUTRAL, true).tint, 0x161616);
        assert_eq!(skin(NEUTRAL, true).on_vivid, 0xffffff);
    }

    #[test]
    fn skies_match_old_frontend() {
        for (kind, want) in [
            (Kind::Clear, [0x007bac, 0x6071aa, 0x69caff, 0xa7bbf9]),
            (Kind::Partly, [0x2d79a5, 0x60729d, 0x7dc7f7, 0xa9bdec]),
            (Kind::Cloudy, [0x627687, 0x687388, 0xacc1d3, 0xb2bed5]),
            (Kind::Fog, [0x67767b, 0x6a747f, 0xb0c1c7, 0xb4bfca]),
            (Kind::Rain, [0x467895, 0x587695, 0x92c6e5, 0xa1c1e4]),
            (Kind::RainHeavy, [0x41789b, 0x54769b, 0x8cc6ec, 0x9dc1ea]),
            (Kind::Snow, [0x467990, 0x597696, 0x92c7df, 0xa2c1e4]),
            (Kind::Thunder, [0x6f6ea2, 0x6f6ea2, 0xb8b7f0, 0xb8b7f0]),
        ] {
            let tint = |night, light| skin(sky(Some(kind), night), light).tint;
            let got = [
                tint(false, true),
                tint(true, true),
                tint(false, false),
                tint(true, false),
            ];
            assert_eq!(got, want, "{kind:?}");
        }
        assert_eq!(sky(None, true), sky(Some(Kind::Cloudy), true));
    }

    #[test]
    fn colors_out_of_gamut_lose_chroma_only() {
        assert_eq!(rgb(0.6, 0.4, 30.0), 0xee1100);
        assert_eq!(rgb(0.5, 0.35, 264.0), 0x033fff);
        assert_eq!(rgb(1.0, 0.1, 100.0), 0xffffff);
        let sum = (0..4000u32).fold(0u64, |sum, i| {
            let l = f64::from(i % 41) / 40.0;
            let c = f64::from(i % 23) / 60.0;
            let h = f64::from(i * 7 % 360);
            (sum * 31 + u64::from(rgb(l, c, h))) % 4_294_967_291
        });
        assert_eq!(sum, 3_353_699_833);
    }

    #[test]
    fn light_tints_are_readable_on_white() {
        for h in 0..360 {
            let tint = solve(4.7, 0xffffff, 0.16, f64::from(h), false);
            assert!(contrast(tint, 0xffffff) >= 4.7);
        }
        assert_eq!(solve(30.0, 0xffffff, 0.1, 0.0, false), 0x000000);
        assert_eq!(solve(30.0, 0x000000, 0.1, 0.0, true), 0xffffff);
    }

    fn close(a: Tone, h: f64, c: f64) -> bool {
        (a.h - h).abs() < 1e-6 && (a.c - c).abs() < 1e-6
    }

    fn square(px: impl Fn(u32) -> [u8; 4]) -> Vec<u8> {
        (0..COVER * COVER).flat_map(px).collect()
    }

    #[test]
    fn cover_takes_its_strongest_hue() {
        let mixed = square(|i| {
            [
                (i * 37 % 256) as u8,
                ((i * 11 + 40) % 256) as u8,
                ((i * 5 + 90) % 256) as u8,
                255,
            ]
        });
        assert!(close(cover(&mixed), 146.70574678600678, 0.16));
        let red = square(|i| {
            if i % 3 == 0 {
                [20, 20, 22, 255]
            } else {
                [210, 60, 40, 255]
            }
        });
        assert!(close(cover(&red), 30.9379668819858, 0.16));
    }

    #[test]
    fn colorless_cover_stays_neutral() {
        assert_eq!(cover(&square(|_| [128, 128, 128, 255])), NEUTRAL);
        assert_eq!(cover(&square(|_| [255, 0, 0, 0])), NEUTRAL);
        assert_eq!(cover(&[]), NEUTRAL);
        assert_eq!(cover(&[200, 10]), NEUTRAL);
    }
}
