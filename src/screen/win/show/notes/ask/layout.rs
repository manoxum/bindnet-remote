//! Onde fica o pedido na doca: o orbe, o texto com os botões por baixo, e à direita a imagem com a prova ao pé.
use super::super::layout::{Place, Plan};
use super::super::scene::Scene;
use super::Sheet;

/// Mais pequena do que isto pode já não se ler: a 60 %, com o outro a 100 %, as letras ficavam com uns 7 píxeis. Não se
/// sabe a escala do outro, por isso recusa também os que, a 200 %, ainda se liam.
const LEGIBLE: f64 = 0.8;
/// Os botões têm sempre estes lugares e o apoio estas linhas: nada salta para debaixo do rato.
const PLACES: i32 = 2;
const LINES: i32 = 3;
/// O lugar que o texto nunca perde para a imagem.
const WORDS: i32 = 270;
const SIDE: i32 = 24;
const ORB: i32 = 128;
const GAP: i32 = 26;
const EDGE: i32 = 18;
const FOOT: i32 = 32;

fn scale((across, down): (i32, i32), (width, high): (i32, i32), u: &dyn Fn(i32) -> i32) -> f64 {
    let most = (width.min(u(1280)) - 2 * u(SIDE) - u(ORB) - 2 * u(GAP) - u(WORDS)).max(1);
    let tallest = (high / 2 - 2 * u(EDGE) - u(FOOT)).max(1);
    (f64::from(most) / f64::from(across)).min(f64::from(tallest) / f64::from(down)).min(1.0)
}

/// Se um pedido deste tamanho se lê neste monitor.
pub fn legible(size: (i32, i32), screen: (i32, i32), dots: i32) -> bool {
    scale(size, screen, &|at| at * dots / 96) >= LEGIBLE
}

pub fn plan(scene: &Scene, sheet: &Sheet, (width, high): (i32, i32), unit: &dyn Fn(i32) -> i32) -> Plan {
    let u = unit;
    let wide = width.min(u(1280));
    let (left, right) = ((width - wide) / 2 + u(SIDE), (width + wide) / 2 - u(SIDE));
    let (orb, gap, edge, foot) = (u(ORB), u(GAP), u(EDGE), u(FOOT));
    let text = left + orb + gap;
    // Em tamanho natural, ou mais pequena se não couber: nunca maior. Mais de metade do monitor fica para a projeção.
    let by = scale(sheet.shot.size, (width, high), u);
    let fits = |size: i32| ((f64::from(size) * by) as i32).max(1);
    let (across, down) = (fits(sheet.shot.size.0), fits(sheet.shot.size.1));
    let end = right - across - gap;
    let (push, tall, between) = (u(178), u(40), u(10));
    let count = scene.buttons.len() as i32;
    let (title, note, pushes) = (u(34), u(21) * LINES, PLACES * tall + (PLACES - 1) * between);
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
        // «Respondo lá» é o último, e fica onde estava quando «Responder» sai.
        buttons: (PLACES - count..PLACES).map(button).collect(),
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
