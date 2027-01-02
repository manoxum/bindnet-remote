//! O orbe do Bindnet, píxel a píxel: o disco com o logótipo, as ondas de quem está ligado e o anel que
//! diz quanto falta. Puro; é o mesmo desenho do programa nativo.
use std::f64::consts::{FRAC_PI_2, TAU};

use super::super::scene::{Ring, Tone};
use super::logo::printed;

pub type Rgb = [f64; 3];

pub const fn rgb(colour: u32) -> Rgb {
    [(colour >> 16 & 0xff) as f64, (colour >> 8 & 0xff) as f64, (colour & 0xff) as f64]
}

pub const CARD: Rgb = rgb(0x151b28);
pub const PRIMARY: Rgb = rgb(0x1fbf86);
pub const WARN: Rgb = rgb(0xefac4d);
pub const DANGER: Rgb = rgb(0xf07076);
pub const INK: Rgb = rgb(0xf2f5f8);
pub const DIM: Rgb = rgb(0x97a2b4);
pub(super) const PAPER: Rgb = rgb(0xf4f8f5);
/// Uma onda nasce, cresce e some em 3,6 s; há três, desencontradas.
const WAVE: f64 = 3.6;
const TURN: f64 = 1.3;
/// O raio do disco, em partes do lado.
pub(super) const DISC: f64 = 0.31;

pub(super) fn mix(under: Rgb, over: Rgb, part: f64) -> Rgb {
    std::array::from_fn(|i| under[i] + (over[i] - under[i]) * part.clamp(0.0, 1.0))
}

/// Como o orbe está: `seconds` faz andar as ondas e o anel.
pub struct Mood {
    pub ring: Option<Ring>,
    pub tone: Tone,
    pub still: bool,
    pub badge: bool,
    pub seconds: f64,
}

/// O centro e o raio do sinal do canto, em partes do lado.
pub const BADGE: (f64, f64) = (0.745, 0.135);

/// `side` × `side` píxeis, sobre a cor da doca, em `0x00RRGGBB`.
pub fn draw(side: i32, mood: &Mood) -> Vec<u32> {
    let (size, logo) = (f64::from(side), printed(side));
    let accent = match mood.tone {
        Tone::Warn => WARN,
        Tone::Bad => DANGER,
        _ => PRIMARY,
    };
    let border = (size * 0.018).max(2.0);
    let waves = [0.0, 1.0, 2.0].map(|n| ((mood.seconds + n * WAVE / 3.0) / WAVE).fract());
    let pixel = |x: i32, y: i32| {
        let at = (f64::from(x) + 0.5 - size / 2.0, f64::from(y) + 0.5 - size / 2.0);
        let r = at.0.hypot(at.1);
        let band = |radius: f64, wide: f64| (wide / 2.0 + 0.5 - (r - radius).abs()).clamp(0.0, 1.0);
        let mut colour = CARD;
        if !mood.still {
            colour = mix(colour, PRIMARY, 0.34 * (1.0 - r / (size / 2.0)));
            for part in waves.into_iter().filter(|_| r > size * 0.29) {
                colour = mix(colour, PRIMARY, 0.65 * (1.0 - part) * band(size * 0.3 * (1.0 + 0.64 * part), 2.0));
            }
        }
        if let Some(ring) = mood.ring {
            let (radius, wide) = (size * 0.404, size * 0.026);
            colour = mix(colour, INK, 0.13 * band(radius, wide));
            let (from, part) = match ring {
                Ring::Part(part) => (0.0, part),
                Ring::Spin => (mood.seconds / TURN * TAU, 0.28),
            };
            let turn = (at.1.atan2(at.0) + FRAC_PI_2 - from).rem_euclid(TAU);
            // A ponta acaba suave num píxel; cheio, não tem ponta.
            let end = if part >= 1.0 { 1.0 } else { ((part * TAU - turn) * r + 0.5).clamp(0.0, 1.0) };
            colour = mix(colour, accent, band(radius, wide) * end);
        }
        let disc = size * DISC;
        colour = mix(colour, if mood.still { DIM } else { PRIMARY }, disc - r + 0.5);
        colour = mix(colour, logo[(y * side + x) as usize], disc - border - r + 0.5);
        if mood.badge {
            let (centre, radius) = (size * (BADGE.0 - 0.5), size * BADGE.1);
            let tone = match mood.tone {
                Tone::Plain => INK,
                Tone::Good => PRIMARY,
                Tone::Warn => WARN,
                Tone::Bad => DANGER,
            };
            colour = mix(colour, tone, radius - (at.0 - centre).hypot(at.1 - centre) + 0.5);
        }
        let [r, g, b] = colour.map(|part| part.round() as u32);
        r << 16 | g << 8 | b
    };
    (0..side * side).map(|at| pixel(at % side, at / side)).collect()
}
