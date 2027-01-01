//! O logótipo do Bindnet, com os mesmos traços do ficheiro SVG. Puro; faz-se uma vez por tamanho.
use std::cell::RefCell;
use std::f64::consts::TAU;
use std::rc::Rc;

use super::orb::{DISC, PAPER, Rgb, mix, rgb};

const PINE: Rgb = rgb(0x0b2b24);
const LEAF: Rgb = rgb(0x1e8a64);
const LIME: Rgb = rgb(0xb8f24a);

type Point = (f64, f64);

/// Um arco do logótipo, de raio 54, no sentido dos ponteiros do relógio.
struct Arc {
    from: Point,
    to: Point,
}

impl Arc {
    /// A distância ao traço; `blunt`: sem pontas redondas.
    fn away(&self, at: Point, blunt: bool) -> f64 {
        const R: f64 = 54.0;
        let (a, b) = (self.from, self.to);
        let (dx, dy) = ((b.0 - a.0) / 2.0, (b.1 - a.1) / 2.0);
        let half = dx.hypot(dy);
        let up = (R * R - half * half).max(0.0).sqrt() / half;
        let centre = (a.0 + dx - dy * up, a.1 + dy + dx * up);
        let angle = |p: Point| (p.1 - centre.1).atan2(p.0 - centre.0);
        let turn = |to: f64| (to - angle(a)).rem_euclid(TAU);
        if turn(angle(at)) <= turn(angle(b)) {
            return ((at.0 - centre.0).hypot(at.1 - centre.1) - R).abs();
        }
        if blunt { f64::INFINITY } else { (at.0 - a.0).hypot(at.1 - a.1).min((at.0 - b.0).hypot(at.1 - b.1)) }
    }
}

const fn arc(from: Point, to: Point) -> Arc {
    Arc { from, to }
}

const DARK: [Arc; 2] = [arc((22.0, 38.73), (66.09, 53.91)), arc((66.09, 53.91), (81.27, 98.0))];
const DARK_GAP: Arc = arc((56.41, 68.43), (43.24, 6.16));
const GREEN: [Arc; 2] = [arc((98.0, 81.27), (53.91, 66.09)), arc((53.91, 66.09), (38.73, 22.0))];
const GREEN_GAP: Arc = arc((63.59, 51.57), (76.76, 113.84));

/// O logótipo num quadrado de 120; `fine`: quantos píxeis tem uma unidade dele.
fn logo(at: Point, fine: f64) -> Rgb {
    let cover = |away: f64, half: f64| ((half - away) * fine + 0.5).clamp(0.0, 1.0);
    let mut colour = PAPER;
    for (strokes, gap, tone) in [(&DARK, &DARK_GAP, PINE), (&GREEN, &GREEN_GAP, LEAF)] {
        let away = strokes.iter().map(|arc| arc.away(at, false)).fold(f64::INFINITY, f64::min);
        colour = mix(colour, tone, cover(away, 6.0) * (1.0 - cover(gap.away(at, true), 9.5)));
    }
    for (x, y, tone) in [(28.48, 91.52, LIME), (91.52, 28.48, PINE)] {
        colour = mix(colour, tone, cover((at.0 - x).hypot(at.1 - y), 11.0));
    }
    colour
}

// O logótipo não muda entre passos, e fazê-lo é quase todo o trabalho.
thread_local! { static LOGO: RefCell<(i32, Rc<Vec<Rgb>>)> = RefCell::default(); }

/// O logótipo para um orbe deste lado, já feito.
pub fn printed(side: i32) -> Rc<Vec<Rgb>> {
    LOGO.with_borrow_mut(|(made, pixels)| {
        if *made != side {
            let half = f64::from(side) / 2.0;
            let scale = f64::from(side) * DISC * 2.0 * 0.64 / 120.0;
            let at = |part: i32| (f64::from(part) + 0.5 - half) / scale;
            let pixel = |(x, y): (f64, f64)| if x.abs().max(y.abs()) < 60.0 { logo((x + 60.0, y + 60.0), scale) } else { PAPER };
            (*made, *pixels) = (side, Rc::new((0..side * side).map(|n| pixel((at(n % side), at(n / side)))).collect()));
        }
        pixels.clone()
    })
}
