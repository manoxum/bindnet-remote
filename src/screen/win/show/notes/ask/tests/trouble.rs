//! O que se diz quando um pedido não se mostra ou não se sabe como acabou, e até quando.
use super::*;

fn after(pane: Pane, now: Instant) -> Ask {
    let mut ask = armed(now);
    ask.take(pane, now);
    ask
}

fn title(ask: &Ask, now: Instant) -> Option<String> {
    ask.scene("X", now).map(|scene| scene.title)
}

#[test]
fn each_failure_says_what_happened_and_offers_no_answer() {
    let now = Instant::now();
    assert_eq!(title(&after(Pane::Gone, now), now), None);
    for (pane, said, press) in [(Pane::Identity, "Não dá para confirmar", Press::There), (Pane::Unknown, "Não se sabe o resultado", Press::Understood)] {
        let mut ask = after(pane, now);
        let scene = ask.scene("X", now).unwrap();
        assert_eq!((scene.title.as_str(), scene.buttons.len(), scene.buttons[0].press), (said, 1, press));
        assert!(scene.ask.is_none() && scene.note.contains('X') && ask.arm().is_none());
        ask.take(Pane::Gone, now);
        assert!(title(&ask, now).is_some(), "o fim do pedido não o apaga");
        ask.understood();
        assert!(!ask.busy());
    }
}

#[test]
fn only_an_unknown_result_outlives_the_prompt() {
    let now = Instant::now();
    for (pane, stays) in [(Pane::Identity, false), (Pane::Unknown, true)] {
        let mut ask = after(pane.clone(), now);
        ask.nothing_there();
        assert_eq!(ask.busy(), stays);
        let mut ask = after(pane, now);
        ask.expire(at(now, 119_000));
        assert!(ask.busy());
        ask.expire(at(now, 120_000));
        assert_eq!(ask.busy(), stays);
    }
}
