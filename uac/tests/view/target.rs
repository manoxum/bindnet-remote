//! De que pedido é cada imagem e cada clique. Na dúvida, não há nem uma coisa nem outra.
use super::answer::{ONE, look, watch};
use super::picture::{give, prompt};
use super::*;

/// Mesmo número de processo e mesma janela, mas nascido depois: é outro.
const NEXT: Prompt = Prompt { born: 8, ..ONE };

#[test]
fn in_doubt_there_is_no_prompt() {
    let good = watch(ONE);
    assert_eq!(good.prompt(), Some(ONE));
    let without = |change: fn(&mut Watch)| {
        let mut watch = good;
        change(&mut watch);
        watch
    };
    for (what, watch) in [
        ("não se sabe o bloqueio", without(|all| all.desktop.unlocked = false)),
        ("bloqueado", without(|all| (all.desktop.unlocked, all.desktop.locked) = (false, true))),
        ("não se sabe a secretária", without(|all| all.desktop.secure = false)),
        ("não há consent.exe", without(|all| all.desktop.consent = false)),
        ("o Ctrl+Alt+Del em foco", without(|all| all.focus = None)),
        ("ainda do tamanho do ecrã", without(|all| all.covers = true)),
        ("com o ecrã do Ctrl+Alt+Del", without(|all| all.menu = true)),
        ("nada se sabe", Watch::default()),
    ] {
        assert_eq!(watch.prompt(), None, "{what}");
        let picture = prompt(456, 376, 1);
        assert!(Look::taken(&good, picture.clone(), &watch).is_none(), "{what}: depois de captar");
        assert!(Look::taken(&watch, picture, &good).is_none(), "{what}: antes de captar");
    }
}

/// O primeiro fechou e o segundo, que esperava, ficou à frente com a mesma imagem.
#[test]
fn the_owner_changing_midway_is_another_prompt() {
    let picture = prompt(456, 376, 1);
    assert!(Look::taken(&watch(ONE), picture.clone(), &watch(NEXT)).is_none());
    let other = Look::taken(&watch(NEXT), picture.clone(), &watch(NEXT)).unwrap();
    let (mut desk, mut board, now) = (Desk::new(ONE), Board::default(), Instant::now());
    assert!(desk.show(other.clone()).is_none(), "não se mostra numa conversa que é do primeiro");
    assert_eq!(give(&mut board, &desk.show(look(&picture)).unwrap()), Ok(Seen::Picture(1)));
    let lag = Some(Duration::ZERO);
    for reply in [Reply::Shown(1), Reply::Arm(1)] {
        desk.hear(&reply.write(), now, lag, || None).unwrap();
    }
    let later = now + Duration::from_secs(1);
    let click = Reply::Click(1, 40, 300).write();
    assert_eq!(desk.hear(&click, later, lag, || Some(other)), Ok(Act::Refuse), "a mesma imagem, mas de outro pedido");
    assert_eq!(desk.hear(&click, later, lag, || Some(look(&picture))), Ok(Act::Click(40, 300)));
}

/// «Mostrar mais detalhes» faz a janela crescer: o clique dado na antiga não conta, e a nova vai inteira.
#[test]
fn a_window_that_changes_size_is_sent_whole() {
    let (small, large) = (prompt(456, 376, 1), prompt(456, 500, 1));
    let (mut desk, mut board, now) = (Desk::new(ONE), Board::default(), Instant::now());
    let lag = Some(Duration::ZERO);
    give(&mut board, &desk.show(look(&small)).unwrap()).unwrap();
    for reply in [Reply::Shown(1), Reply::Arm(1)] {
        desk.hear(&reply.write(), now, lag, || None).unwrap();
    }
    let later = now + Duration::from_secs(1);
    assert_eq!(desk.hear(&Reply::Click(1, 40, 300).write(), later, lag, || Some(look(&large))), Ok(Act::Refuse));
    assert_eq!(give(&mut board, &desk.show(look(&large)).unwrap()), Ok(Seen::Picture(2)));
    assert_eq!(board.picture(), Some(&large));
}
