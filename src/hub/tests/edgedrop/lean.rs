//! A volta sem a conta daqui ter passado a borda: o ponteiro do nó é acelerado pelo sistema dele.
use super::guard::dragging_there;
use super::*;
use crate::dropzone::GHOSTS;

/// O Windows acelera o movimento: o ponteiro lá chega à borda com a conta daqui ainda a meio.
#[tokio::test]
async fn dragging_towards_the_door_is_enough_though_the_count_here_is_short_of_it() {
    let dir = tree("aceleracao");
    let (a, b) = dragging_there(&dir, false, true).await;
    a.input(Input::Motion(900.0, 0.0));
    a.input(Input::Motion(-200.0, 0.0));
    settle().await;
    DROPPED.set(vec![dir.join("enviar/nota.txt")]);
    let _ = b.events.send(Event::Window(Moved::Held(Side::Left)));
    sleep(Duration::from_millis(200)).await;
    assert!(GHOSTS.with_borrow(|all| all.iter().any(|ghost| ghost.1)));
    let _ = std::fs::remove_dir_all(dir);
}

/// Uma faixa aberta por engano (botão premido, sem arrasto) não pode travar o arrasto a sério que vem logo a seguir.
#[tokio::test]
async fn a_real_drag_right_after_an_empty_strip_opens_another() {
    let dir = tree("vazia-e-arrasto");
    let (a, _b) = ready(&dir, true).await;
    UNUSED.set(true);
    held(&a);
    settle().await;
    crate::appwindow::doors::DRAGGING.set(true);
    held(&a);
    settle().await;
    assert_eq!(SHOWN.with_borrow(Vec::len), 2);
    let _ = std::fs::remove_dir_all(dir);
}
