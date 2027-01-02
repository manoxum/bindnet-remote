//! O que faz esperar, e o que obriga a recomeçar.
use super::*;
use crate::screen::win::show::notes::ask::layout::legible;

const SIZE: (u16, u16) = (456, 376);

/// A mesma imagem, mudada nestas linhas, à esquerda.
fn changed(number: u32, rows: &[usize]) -> Pane {
    let Pane::Picture { age, width, height, word, mut pixels, .. } = picture(number, SIZE) else { unreachable!() };
    rows.iter().for_each(|row| pixels[row * 456 * 3..][..30].fill(9));
    Pane::Picture { number, age, width, height, word, pixels }
}

/// A mesma imagem com um quadrado mudado no canto de cima, à esquerda.
fn touched(number: u32) -> Pane {
    changed(number, &[0])
}

#[test]
fn what_is_near_the_click_or_above_it_has_to_settle() {
    let now = Instant::now();
    let mut ask = armed(now);
    ask.take(touched(8), at(now, 1000));
    assert_eq!(click(&mut ask, 1, (5, 5), at(now, 2000)), None, "era a anterior");
    assert_eq!(click(&mut ask, 2, (5, 5), at(now, 2000)), None, "ainda não se vê");
    assert!(ask.painted(2, at(now, 2000)));
    assert_eq!(click(&mut ask, 2, (70, 70), at(now, 2600)), None, "ao lado do que mudou");
    assert_eq!(click(&mut ask, 2, (400, 300), at(now, 2600)), None, "pode ter sido o nome que mudou");
    assert!(ask.moving() && ask.scene("X", now).unwrap().note.contains("a mudar"));
    assert_eq!(click(&mut ask, 2, (400, 300), at(now, 2700)), Some(Reply::Click(8, 400, 300)));
    assert!(!ask.moving());
    // Por baixo e longe, não impede o rato; uma tecla não diz onde cai, e essa espera.
    ask.take(changed(9, &[0, 370]), at(now, 4000));
    assert!(ask.painted(3, at(now, 4000)));
    ask.key_down(Key::Enter, true, at(now, 4100));
    assert!(ask.moving() && ask.key_up(Key::Enter, true, at(now, 4150)).is_none());
    assert_eq!(click(&mut ask, 3, (400, 200), at(now, 4200)), Some(Reply::Click(9, 400, 200)));
}

#[test]
fn another_size_waits_all_over_from_when_it_is_seen() {
    let now = Instant::now();
    let mut ask = armed(now);
    ask.take(picture(9, (456, 500)), at(now, 3000));
    ask.armed();
    assert!(ask.arming() && !ask.restarts(), "ainda não se vê");
    assert!(ask.painted(2, at(now, 3100)));
    assert!(ask.arming() && ask.restarts() && !ask.restarts());
    ask.armed();
    assert!(ask.holds_keys());
}

#[test]
fn pictures_that_keep_coming_do_not_stop_the_wait() {
    let now = Instant::now();
    let mut ask = Ask::default();
    ask.take(picture(1, SIZE), now);
    assert!(ask.painted(1, now) && ask.arm().is_some());
    ask.take(touched(2), at(now, 1200));
    ask.armed();
    assert!(!ask.holds_keys(), "a espera passou com a imagem por ver");
    assert!(ask.painted(2, at(now, 1250)) && ask.holds_keys());
}

#[test]
fn what_was_covered_has_to_be_asked_for_again() {
    let now = Instant::now();
    let mut ask = armed(now);
    ask.touch(1, (5, 5), at(now, 1000));
    ask.key_down(Key::Enter, true, at(now, 1000));
    ask.hidden();
    assert!(!ask.holds_keys() && ask.arm().is_none());
    assert_eq!((ask.click(1, (5, 5), at(now, 1100)), ask.key_up(Key::Enter, true, at(now, 1100))), (None, None));
    assert!(ask.painted(1, at(now, 2000)));
    assert_eq!((ask.shown(), ask.arm()), (None, Some(Reply::Arm(7))), "já se tinha dito que se viu");
}

#[test]
fn a_slow_link_waits_longer_each_time_up_to_a_limit() {
    let now = Instant::now();
    let mut ask = armed(now);
    ask.take(Pane::Again, at(now, 1000));
    assert_eq!(click(&mut ask, 1, (5, 5), at(now, 2099)), None);
    assert_eq!(click(&mut ask, 1, (5, 5), at(now, 2100)), Some(Reply::Click(7, 5, 5)));
    for _ in 0..9 {
        ask.take(Pane::Again, at(now, 3000));
    }
    assert_eq!(click(&mut ask, 1, (5, 5), at(now, 4900)), Some(Reply::Click(7, 5, 5)));
}

#[test]
fn what_cannot_be_read_cannot_be_answered() {
    assert!(legible((456, 376), (1920, 1080), 96) && legible((684, 564), (1920, 1080), 96) && legible((456, 376), (1366, 768), 96));
    assert!(!legible((912, 1400), (1920, 1080), 96) && !legible((912, 752), (1920, 1080), 96));
    let now = Instant::now();
    let mut ask = armed(now);
    ask.fits(false);
    let scene = ask.scene("X", now).unwrap();
    assert!(scene.ask.is_none() && scene.buttons.len() == 1 && scene.buttons[0].press == Press::There);
    assert!(!ask.holds_keys() && !ask.painted(1, now) && ask.arm().is_none());
    ask.fits(true);
    assert!(ask.painted(1, now) && ask.arm().is_some(), "volta a caber: pede-se outra vez");
}

#[test]
fn nothing_jumps_when_it_arms() {
    let now = Instant::now();
    let mut seen = Ask::default();
    seen.take(picture(7, SIZE), now);
    let places = |ask: &Ask| plan(&ask.scene("X", now).unwrap(), (1920, 1080), 96, |_, _| 10);
    let (before, after) = (places(&seen), places(&armed(now)));
    assert_eq!((before.buttons.len(), after.buttons.len()), (2, 1));
    assert_eq!((before.buttons[1], before.picture, before.height), (after.buttons[0], after.picture, after.height));
}

#[test]
fn the_extra_wait_comes_down_when_an_answer_counts() {
    let now = Instant::now();
    for (answered, wait) in [(true, 700), (false, 1100)] {
        let mut ask = armed(now);
        ask.take(Pane::Again, at(now, 1000));
        if answered {
            assert!(click(&mut ask, 1, (5, 5), at(now, 3000)).is_some());
        }
        ask.take(Pane::Gone, at(now, 3100));
        ask.take(picture(8, SIZE), at(now, 4000));
        assert!(ask.painted(2, at(now, 4000)) && ask.arm().is_some());
        ask.armed();
        assert_eq!(click(&mut ask, 2, (5, 5), at(now, 4000 + wait - 1)), None);
        assert!(click(&mut ask, 2, (5, 5), at(now, 4000 + wait)).is_some());
    }
}
