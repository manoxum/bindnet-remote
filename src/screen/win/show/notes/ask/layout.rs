//! Onde fica o pedido na doca: o orbe, o texto com os botões por baixo, e à direita a imagem com a prova ao pé.
use super::super::layout::{Place, Plan, TEXT};
use super::super::scene::Scene;
use super::Sheet;

/// O lugar que o texto nunca perde para a imagem.
const WORDS: i32 = 270;

pub fn plan(scene: &Scene, sheet: &Sheet, (width, high): (i32, i32), unit: &dyn Fn(i32) -> i32, measure: &dyn Fn(&str, (i32, i32)) -> i32) -> Plan {
    let u = unit;
    let wide = width.min(u(1280));
    let (left, right) = ((width - wide) / 2 + u(24), (width + wide) / 2 - u(24));
    let (orb, gap, edge, foot) = (u(128), u(26), u(18), u(32));
    let text = left + orb + gap;
    // Em tamanho natural, ou mais pequena se não couber: nunca maior. Mais de metade do monitor fica para a projeção.
    let (across, down) = sheet.shot.size;
    let (most, tallest) = ((right - text - u(WORDS) - gap).max(1), (high / 2 - 2 * edge - foot).max(1));
    let fits = |size: i32| {
        let by = (f64::from(most) / f64::from(across)).min(f64::from(tallest) / f64::from(down)).min(1.0);
        ((f64::from(size) * by) as i32).max(1)
    };
    let (across, down) = (fits(across), fits(down));
    let end = right - across - gap;
    let (push, tall, between) = (u(178), u(40), u(10));
    let count = scene.buttons.len() as i32;
    let lines = (measure(&scene.note, TEXT) / (end - text).max(1) + 1).min(3);
    let (title, note, pushes) = (u(34), u(21) * lines, count * tall + (count - 1).max(0) * between);
    let words = title + note + u(16) + pushes;
    let height = (down + foot).max(words).max(orb) + 2 * edge;
    let (top, from) = ((height - words) / 2, (height - down - foot) / 2);
    let first = top + title + note + u(16);
    let button = |at: i32| [text, first + at * (tall + between), text + push, first + at * (tall + between) + tall];
    Plan {
        height,
        orb: [left, (height - orb) / 2, orb],
        title: [text, top, end, top + title],
        note: [text, top + title, end, top + title + note],
        buttons: (0..count).map(button).collect(),
        picture: [right - across, from, right, from + down],
        proof: [right - across.max(u(200)), from + down, right, from + down + foot],
        ..Plan::default()
    }
}

/// O ponto da doca, em píxeis da imagem do pedido.
pub fn inside([left, top, right, bottom]: Place, (width, height): (i32, i32), (x, y): (i32, i32)) -> Option<(u16, u16)> {
    let hit = (left..right).contains(&x) && (top..bottom).contains(&y);
    let scale = |at: i32, size: i32, of: i32| ((i64::from(at) * 2 + 1) * i64::from(size) / (i64::from(of) * 2)) as u16;
    hit.then(|| (scale(x - left, width, right - left), scale(y - top, height, bottom - top)))
}
