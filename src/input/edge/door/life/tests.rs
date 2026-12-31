//! As sequências que falharam no Windows a 2026-12-31.
use super::*;

const OVER: Seen = Seen { over: true, files: true, left: false, at_edge: false, carrying: false, answer: None };

fn pushing(answer: Option<bool>) -> Seen {
    Seen { at_edge: true, answer, ..OVER }
}

#[test]
fn a_drag_slow_to_enter_keeps_the_zone_as_long_as_the_circle() {
    // A faixa fechava aos 1,8 s e o círculo ficava: largava-se no ícone por baixo.
    let mut life = Life::default();
    for _ in 0..1000 {
        assert_eq!(life.step(Seen::default()), Act::Nothing);
        assert!(life.stays(true));
    }
    assert_eq!(life.step(OVER), Act::Nothing, "quando entra, há onde largar");
    assert!(!{
        life.step(Seen::default());
        life.stays(false)
    });
    assert_eq!(life.why(), "o círculo saiu");
}

#[test]
fn the_button_up_before_the_drop_arrives_does_not_destroy_it() {
    let mut life = Life::default();
    life.step(OVER);
    for _ in 0..GRACE - 1 {
        assert!(life.stays(false), "o largar ainda vem a caminho");
    }
    life.finish();
    assert!(!life.stays(false));
    assert_eq!(life.why(), "largado");
    let mut silent = Life::default();
    silent.step(OVER);
    assert_eq!((0..GRACE * 2).filter(|_| silent.stays(false)).count() as u32, GRACE - 1, "não fica para sempre");
}

#[test]
fn a_refusal_of_the_hub_leaves_the_zone_and_asks_again_later() {
    // O SHOWN preso: depois de uma recusa não se voltava a pedir.
    let mut life = Life::default();
    let asked: Vec<_> = (0..AGAIN * 2 + 1).filter(|_| life.step(pushing(None)) == Act::Ask).collect();
    assert_eq!(asked, [0, AGAIN, AGAIN * 2]);
    assert!(life.stays(true));
}

#[test]
fn passing_near_asks_nothing_and_at_the_edge_it_is_taken_once() {
    let mut life = Life::default();
    assert_eq!(life.step(Seen { answer: Some(true), ..OVER }), Act::Nothing, "perto não é empurrar");
    assert_eq!(life.step(pushing(None)), Act::Ask);
    assert_eq!(life.step(pushing(Some(true))), Act::Cancel);
    assert_eq!(life.step(pushing(Some(true))), Act::Nothing, "um só Escape");
    assert!(life.stays(false), "falta o arrasto sair");
    assert_eq!(life.step(Seen { over: false, left: true, ..pushing(Some(true)) }), Act::Caught);
    assert!(!life.stays(false));
    assert_eq!(life.why(), "o arrasto foi apanhado");
}

#[test]
fn a_drag_without_files_or_already_crossing_asks_nothing() {
    let mut life = Life::default();
    assert_eq!(life.step(Seen { files: false, ..pushing(None) }), Act::Nothing);
    assert_eq!(life.step(Seen { carrying: true, ..pushing(None) }), Act::Nothing);
    assert_eq!(life.step(pushing(Some(false))), Act::Nothing, "o centro disse que não é para apanhar");
}

#[test]
fn the_rat_is_never_held_by_something_already_closed() {
    assert_eq!(holds(true, 0, 0, 2, false, true, true), (true, false), "a zona pergunta por si");
    assert_eq!(holds(false, 2, 2, 2, false, false, true), (true, false));
    assert_eq!(holds(false, 2, 1, 1, false, false, true), (false, false), "só o lado da faixa aberta");
    assert_eq!(holds(false, 0, 2, 2, false, false, true), (true, true), "sem faixa, pergunta-se sempre");
    assert_eq!(holds(false, 0, 2, 2, false, true, true), (false, false));
    assert_eq!(holds(true, 0, 2, 2, false, false, false), (false, false), "sem botão");
    assert_eq!(holds(true, 0, 2, 2, true, false, true), (false, false), "a atravessar");
}

#[test]
fn an_escape_that_cancelled_nothing_is_sent_again() {
    // Homex, 18:16:09: apanhado, o arrasto nunca saiu, e a zona fechou 1 s depois sem nada.
    let mut life = Life::default();
    assert_eq!(life.step(pushing(Some(true))), Act::Cancel);
    let sent: Vec<_> = (1..=GRACE).filter(|_| life.step(pushing(Some(true))) == Act::Cancel).collect();
    assert_eq!(sent, [RETRY, RETRY * 2, RETRY * 3, RETRY * 4], "com o arrasto ainda lá dentro, e sem insistir para sempre");
    for _ in 0..GRACE {
        life.stays(false);
    }
    assert_eq!(life.why(), "o Escape não cancelou o arrasto");
}
