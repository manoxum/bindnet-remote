//! Um pedido de UAC na doca, sem abrir janelas: o que conta como resposta e onde cai.
use super::layout::inside;
use super::*;
use crate::screen::win::show::notes::dock::{hand::Hit, motion::Shown};
use crate::screen::win::show::notes::layout::plan;
use crate::screen::win::show::notes::scene::Press;

mod trouble;

/// Uma janela clara com dois botões, para se ver o sítio deles.
pub fn picture(number: u32, (width, height): (u16, u16)) -> Pane {
    let (w, h) = (usize::from(width), usize::from(height));
    let colour = |at: usize| {
        let (x, y) = (at % w, at / w);
        let button = (h * 3 / 4..h * 7 / 8).contains(&y) && (w / 16..w * 15 / 16).contains(&x) && !(w * 15 / 32..w * 17 / 32).contains(&x);
        if y < h / 5 {
            [0xd4, 0x78, 0x00]
        } else if button {
            [0xcc; 3]
        } else {
            [0xf3; 3]
        }
    };
    Pane::Picture { number, width, height, word: "girassol".into(), pixels: (0..w * h).flat_map(colour).collect() }
}

fn at(from: Instant, millis: u64) -> Instant {
    from + Duration::from_millis(millis)
}

/// À vista e com «Responder» carregado, já depois da espera.
pub fn armed(from: Instant) -> Ask {
    let mut ask = Ask::default();
    ask.take(picture(7, (456, 376)), from);
    assert_eq!(ask.painted(1, from), Some(Reply::Shown(7)));
    assert_eq!(ask.arm(), Some(Reply::Arm(7)));
    ask.armed();
    ask
}

#[test]
fn nothing_counts_until_it_is_seen_and_armed() {
    let now = Instant::now();
    let mut ask = Ask::default();
    ask.take(picture(7, (456, 376)), now);
    assert!(ask.arm().is_none() && ask.click(1, (5, 5), at(now, 5000)).is_none(), "ainda não está à vista");
    assert_eq!(ask.painted(2, now), None, "outra imagem");
    assert_eq!(ask.painted(1, now), Some(Reply::Shown(7)));
    assert_eq!(ask.painted(1, now), None, "diz-se uma vez");
    assert!(ask.click(1, (5, 5), at(now, 5000)).is_none() && !ask.holds_keys(), "falta «Responder»");
    assert_eq!(ask.arm(), Some(Reply::Arm(7)));
    assert!(ask.arm().is_none() && ask.click(1, (5, 5), at(now, 5000)).is_none(), "falta a espera");
    ask.armed();
    assert_eq!(ask.click(1, (5, 6), at(now, 5000)), Some(Reply::Click(7, 5, 6)));
    assert_eq!(ask.click(1, (5, 6), at(now, 5200)), None, "um duplo clique responde uma vez");
}

#[test]
fn a_picture_that_changed_has_to_settle_first() {
    let now = Instant::now();
    let mut ask = armed(now);
    ask.take(picture(8, (456, 376)), at(now, 1000));
    assert_eq!(ask.click(1, (5, 5), at(now, 2000)), None, "era a anterior");
    assert_eq!(ask.click(2, (5, 5), at(now, 2000)), None, "ainda não se vê");
    ask.painted(2, at(now, 2000));
    assert_eq!(ask.click(2, (5, 5), at(now, 2300)), None);
    assert_eq!(ask.click(2, (5, 5), at(now, 2400)), Some(Reply::Click(8, 5, 5)));
    // De outro tamanho, os botões mudaram de sítio: a espera inteira outra vez, e só depois de se ver.
    ask.take(picture(9, (456, 500)), at(now, 3000));
    ask.armed();
    assert!(ask.arming());
    ask.painted(3, at(now, 3100));
    ask.armed();
    assert!(ask.holds_keys());
}

#[test]
fn keys_count_only_when_pressed_and_let_go_here() {
    let now = Instant::now();
    let mut ask = armed(now);
    assert_eq!(ask.key_up(Key::Enter, at(now, 1000)), None, "foi premida antes");
    ask.key_down(Key::Enter, true, at(now, 1000));
    assert_eq!(ask.key_up(Key::Enter, at(now, 1100)), None, "já vinha premida");
    ask.key_down(Key::Enter, false, at(now, 1200));
    assert_eq!(ask.key_up(Key::Tab, at(now, 1250)), None);
    assert_eq!(ask.key_up(Key::Enter, at(now, 1300)), Some(Reply::Press(7, Key::Enter)));
    assert!(!ask.key_down(Key::Escape, false, at(now, 2000)) && !ask.key_down(Key::Escape, true, at(now, 4000)));
    assert!(ask.key_down(Key::Escape, true, at(now, 5000)), "mantida, sai da projeção");
    assert_eq!(ask.key_up(Key::Escape, at(now, 5100)), None, "e não responde");
}

#[test]
fn the_end_takes_everything_and_the_next_starts_over() {
    let now = Instant::now();
    for end in [Pane::Gone, Pane::Identity, Pane::Unknown] {
        let mut ask = armed(now);
        ask.take(end, now);
        assert!(!ask.open() && !ask.holds_keys() && ask.click(1, (5, 5), at(now, 9000)).is_none());
        ask.take(picture(1, (456, 376)), now);
        assert!(ask.scene("X", now).unwrap().ask.is_some(), "um pedido novo passa à frente do que correu mal");
        assert_eq!(ask.click(1, (5, 5), at(now, 9000)), None, "o clique no anterior não serve neste");
        assert!(ask.painted(2, now).is_some() && !ask.holds_keys());
    }
}

#[test]
fn a_click_falls_where_it_was_seen() {
    let place = [100, 50, 328, 238];
    assert_eq!(inside(place, (456, 376), (100, 50)), Some((1, 1)));
    assert_eq!(inside(place, (456, 376), (327, 237)), Some((455, 375)));
    assert!(inside(place, (456, 376), (328, 100)).is_none() && inside(place, (456, 376), (99, 100)).is_none());
    assert_eq!(inside([0, 0, 456, 376], (456, 376), (455, 3)), Some((455, 3)), "em tamanho natural é o mesmo ponto");
}

#[test]
fn only_a_whole_press_in_the_same_place_is_one() {
    let now = Instant::now();
    let rough = |text: &str, (size, _): (i32, i32)| text.chars().count() as i32 * size / 2;
    let shown = |ask: &Ask| {
        let scene = ask.scene("X", now).unwrap();
        let plan = plan(&scene, (1920, 1080), 96, rough);
        let tall = plan.height;
        Shown { scene, plan, dots: 96, hover: None, tall, wanted: tall, away: 0, since: now, calm: false, told: 0 }
    };
    let dock = shown(&armed(now));
    let [left, top, ..] = dock.plan.picture;
    let (here, near, far) = ((left + 50, top + 50), (left + 52, top + 50), (left + 90, top + 50));
    let down = dock.hit(here).map(|hit| (hit, here));
    assert_eq!(dock.released(down, near), Some(Hit::Picture(1, (52, 50))));
    assert_eq!((dock.released(down, far), dock.released(None, here)), (None, None), "arrastar não é carregar");
    let button = dock.plan.buttons[0];
    assert_eq!(dock.released(down, (button[0] + 5, button[1] + 5)), None, "começou na imagem");
    let mut seen = Ask::default();
    seen.take(picture(7, (456, 376)), now);
    assert_eq!(shown(&seen).hit(here), None, "sem «Responder», a imagem só se vê");
    assert_eq!(shown(&seen).untold(), Some(1));
}
