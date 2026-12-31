//! Ir e voltar sem largar, com o arrasto começado no computador controlado.
use std::time::Duration;

use tokio::time::sleep;

use super::guard::dragging_there;
use super::*;
use crate::dragout::PREPARED;
use crate::dropzone::{GHOSTS, RESUMED};

/// Começado em `b`, trazido para casa, e levado de volta sem largar: recomeça lá, e outra vez.
#[tokio::test]
async fn carried_home_and_back_the_drag_goes_on_there() {
    let dir = tree("ida-volta");
    let (a, mut b) = dragging_there(&dir, true, true).await;
    for round in 1..=2 {
        assert_eq!(GHOSTS.with_borrow(Vec::len), round);
        sleep(Duration::from_millis(100)).await;
        b.did();
        a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
        settle().await;
        let files = PREPARED.with_borrow(Clone::clone);
        assert!(files.len() == round && files[round - 1] == [dir.join("enviar/nota.txt")], "{files:?}");
        assert!(b.did().contains(&Act::Button(272, true)));
        assert_eq!(RESUMED.get(), round, "a porta de lá diz que é um regresso");
        assert!(!dir.join("apontada/nota.txt").exists(), "nada se copia");
        DROPPED.set(vec![dir.join("enviar/nota.txt")]);
        a.input(Input::Motion(600.0, 0.0));
        a.input(Input::Motion(-5000.0, 0.0));
        settle().await;
        let _ = b.events.send(Event::Window(Moved::Held(Side::Left)));
        sleep(Duration::from_millis(100)).await;
        assert!(b.did().contains(&Act::Button(272, false)), "o botão injetado não fica premido");
    }
    sleep(Duration::from_millis(400)).await;
    a.input(Input::Button(272, false));
    assert!(arrives(&dir.join("apontada/nota.txt")).await);
    assert!(dir.join("enviar/nota.txt").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn resumed_there_and_released_nothing_stays_pressed_and_the_files_stay() {
    let dir = tree("volta-larga");
    let (a, mut b) = dragging_there(&dir, true, true).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    settle().await;
    b.did();
    a.input(Input::Button(272, false));
    settle().await;
    assert!(b.did().contains(&Act::Button(272, false)));
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = b.events.send(Event::Look(Box::new(move |hub| drop(tell.send(hub.peers[ID].held.is_empty())))));
    assert!(told.await.unwrap());
    assert!(dir.join("enviar/nota.txt").exists() && !dir.join("apontada/nota.txt").exists());
    let _ = std::fs::remove_dir_all(dir);
}
