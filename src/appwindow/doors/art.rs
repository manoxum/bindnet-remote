//! O desenho da porta onde não há compositor que o faça (Windows): o mesmo meio círculo da extensão
//! do GNOME, píxel a píxel, com transparência. Puro: ensaia-se em qualquer sistema.
use crate::wire::frames::Side;

pub const RADIUS: f64 = 120.0;
pub const GLOW: f64 = 28.0;
/// O maior que a porta chega a ficar (a engolir).
pub const LARGEST: f64 = 1.4;
pub const DEEP: i32 = ((RADIUS + GLOW) * LARGEST) as i32;

/// Fundo, realce e o seu fundo, claro e escuro.
const LIGHT: [u32; 3] = [0xffffff, 0x087e58, 0xe6f4ee];
const DARK: [u32; 3] = [0x151b28, 0x1fbf86, 0x14332a];

pub struct Canvas {
    pub width: i32,
    pub height: i32,
    /// Vermelho, verde, azul e opacidade, sem multiplicar.
    pub pixels: Vec<[u8; 4]>,
}

/// Onde fica o centro do círculo (na fronteira) dentro do desenho desse lado.
pub fn centre(side: Side) -> (i32, i32) {
    match side {
        Side::Left => (0, DEEP),
        Side::Right => (DEEP, DEEP),
        Side::Top => (DEEP, 0),
        Side::Bottom => (DEEP, DEEP),
    }
}

fn rgb(colour: u32) -> [f64; 3] {
    [16, 8, 0].map(|shift| f64::from(colour >> shift & 0xff))
}

fn mix(from: [f64; 3], to: [f64; 3], part: f64) -> [f64; 3] {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * part.clamp(0.0, 1.0))
}

/// Cor por cima de cor, com opacidade.
fn over((below, alpha): ([f64; 3], f64), above: [f64; 3], cover: f64) -> ([f64; 3], f64) {
    let total = cover + alpha * (1.0 - cover);
    if total <= 0.0 {
        return (below, 0.0);
    }
    (std::array::from_fn(|i| (above[i] * cover + below[i] * alpha * (1.0 - cover)) / total), total)
}

/// `returning`: âmbar, anéis tracejados e a seta a apontar para dentro (legível sem a cor).
pub fn draw(side: Side, hot: bool, light: bool, scale: f64, returning: bool) -> Canvas {
    let [back, accent, tint] = (if light { LIGHT } else { DARK }).map(rgb);
    let accent = if returning { rgb(0xe08a00) } else { accent };
    let way_out = if returning { -1.0 } else { 1.0 };
    let (width, height) = if side.vertical() { (DEEP, 2 * DEEP) } else { (2 * DEEP, DEEP) };
    let (cx, cy) = centre(side);
    let radius = RADIUS * scale.clamp(0.0, LARGEST);
    let inward = match side {
        Side::Left => (1.0, 0.0),
        Side::Right => (-1.0, 0.0),
        Side::Top => (0.0, 1.0),
        Side::Bottom => (0.0, -1.0),
    };
    let rings = [(4.0, if hot { 6.0 } else { 3.5 }, 1.0), (15.0, 1.5, if hot { 0.8 } else { 0.35 }), (24.0, 1.0, if hot { 0.45 } else { 0.15 })];
    // A seta, a apontar para fora: dois traços, na parte funda do meio círculo.
    let tip = (inward.0 * radius * 0.52, inward.1 * radius * 0.52 - if side.vertical() { 30.0 } else { 0.0 });
    let arms = [1.0, -1.0].map(|way| (tip.0 + way_out * inward.0 * 8.0 - inward.1 * way * 9.0, tip.1 + way_out * inward.1 * 8.0 + inward.0 * way * 9.0));
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let at = (f64::from(x - cx) + 0.5, f64::from(y - cy) + 0.5);
            let r = at.0.hypot(at.1);
            let mut pixel = (accent, 0.0);
            if r > radius - 8.0 && r < radius + GLOW {
                let part = 1.0 - ((r - radius + 8.0) / (GLOW + 8.0));
                pixel = over(pixel, accent, part * if hot { 0.55 } else { 0.30 });
            }
            let inside = (radius - 4.0 - r + 0.5).clamp(0.0, 1.0);
            if inside > 0.0 {
                let part = r / (radius - 4.0).max(1.0);
                let middle = if hot { mix(tint, accent, 0.22) } else { tint };
                let fill = if part < 0.65 {
                    mix(middle, if hot { tint } else { back }, part / 0.65)
                } else {
                    mix(if hot { tint } else { back }, back, (part - 0.65) / 0.35)
                };
                pixel = over(pixel, fill, inside * 0.97);
                for arm in arms {
                    let cover = (2.0 - distance(at, tip, arm)).clamp(0.0, 1.0);
                    pixel = over(pixel, accent, cover);
                }
            }
            for (inset, line, alpha) in rings {
                let cover = (line / 2.0 + 0.5 - (r - (radius - inset)).abs()).clamp(0.0, 1.0);
                let gap = returning && (at.1.atan2(at.0) * 14.0).sin() < 0.0;
                pixel = over(pixel, accent, if gap { 0.0 } else { cover * alpha });
            }
            let [r, g, b] = pixel.0;
            pixels.push([r as u8, g as u8, b as u8, (pixel.1 * 255.0) as u8]);
        }
    }
    Canvas { width, height, pixels }
}

/// A distância de um ponto a um traço.
fn distance(at: (f64, f64), from: (f64, f64), to: (f64, f64)) -> f64 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let part = (((at.0 - from.0) * dx + (at.1 - from.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (at.0 - from.0 - part * dx).hypot(at.1 - from.1 - part * dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_disc_hangs_from_the_border_on_every_side() {
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            let canvas = draw(side, false, true, 1.0, false);
            let (cx, cy) = centre(side);
            let alpha = |x: i32, y: i32| canvas.pixels[(y.clamp(0, canvas.height - 1) * canvas.width + x.clamp(0, canvas.width - 1)) as usize][3];
            assert!(alpha(cx, cy) > 200, "cheio junto à fronteira");
            let corner = (if cx == 0 { canvas.width } else { 0 }, if cy == 0 { canvas.height } else { 0 });
            assert_eq!(alpha(corner.0, corner.1), 0, "fora do círculo não se vê nada");
        }
    }

    /// Com `BINDNET_DOOR_SHOTS=<pasta>`, escreve o desenho do Windows para o ver (sem o texto, que é do GDI).
    #[test]
    fn shots_when_asked() {
        let Ok(folder) = std::env::var("BINDNET_DOOR_SHOTS") else { return };
        for (name, light, back) in [("claro", true, 0x5e2750u32), ("escuro", false, 0x262626)] {
            let frames = [(false, 0.3), (false, 1.0), (true, 1.08), (true, 1.14)].map(|(hot, scale)| draw(Side::Right, hot, light, scale, false));
            let (width, height) = (frames[0].width, frames[0].height);
            let mut file = format!("P6\n{} {height}\n255\n", width * 4).into_bytes();
            for y in 0..height {
                for frame in &frames {
                    for x in 0..width {
                        let [r, g, b, a] = frame.pixels[(y * width + x) as usize];
                        let blend = |top: u8, shift: u32| ((u32::from(top) * u32::from(a) + (back >> shift & 0xff) * (255 - u32::from(a))) / 255) as u8;
                        file.extend([blend(r, 16), blend(g, 8), blend(b, 0)]);
                    }
                }
            }
            std::fs::write(format!("{folder}/windows-{name}.ppm"), file).expect("a pasta existe");
        }
    }
}
