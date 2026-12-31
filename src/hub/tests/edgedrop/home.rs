//! Ida, volta e ida sem largar: o que se leva continua na mão, e só ao largar se decide.
use std::time::Duration;

use tokio::time::sleep;

use super::ghost::crossed;
use super::*;
use crate::dropzone::{GHOSTS, LANDS, SPOT, Spot};

fn back(a: &Computer) {
    a.input(Input::Motion(-5000.0, 0.0));
}

/// A entrada e a janela chegam por canais diferentes: a janela só depois de a entrada estar tratada.
async fn again(a: &Computer) {
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    settle().await;
    held(a);
}

/// Quantas referências seguiram o ponteiro daqui (`local`) e quantas se mostraram no outro.
fn ghosts() -> (usize, usize) {
    GHOSTS.with_borrow(|all| (all.iter().filter(|ghost| ghost.1).count(), all.iter().filter(|ghost| !ghost.1).count()))
}

/// Espera pelo estado: com a máquina carregada um só passo pode não chegar.
async fn ghosts_become(expected: (usize, usize), why: &str) {
    for _ in 0..100 {
        if ghosts() == expected {
            return;
        }
        settle().await;
    }
    assert_eq!(ghosts(), expected, "{why}");
}

#[tokio::test]
async fn there_and_back_and_there_again_still_delivers() {
    let dir = tree("vaivem");
    let (a, _b) = crossed(&dir).await;
    for turn in 1..=2 {
        back(&a);
        ghosts_become((turn, turn), "em casa continua na mão, lá desaparece").await;
        again(&a).await;
        ghosts_become((turn, turn + 1), "do outro lado volta a aparecer").await;
    }
    sleep(Duration::from_millis(400)).await;
    a.input(Input::Button(272, false));
    assert!(arrives(&dir.join("apontada/nota.txt")).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn dropped_back_home_stays_here_and_nothing_is_sent() {
    let dir = tree("larga-casa");
    std::fs::create_dir_all(dir.join("aqui")).unwrap();
    let (a, _b) = crossed(&dir).await;
    back(&a);
    ghosts_become((1, 1), "em casa continua na mão, lá desaparece").await;
    SPOT.set(Spot::Folder(Some(dir.join("aqui"))));
    crate::dropzone::land();
    assert!(arrives(&dir.join("aqui/pasta/dentro")).await);
    again(&a).await;
    a.input(Input::Button(272, false));
    sleep(Duration::from_millis(200)).await;
    assert!(!dir.join("apontada/nota.txt").exists(), "largado em casa, o transporte acabou");
    assert!(dir.join("enviar/nota.txt").exists(), "nunca se move");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn escape_at_home_or_losing_the_link_ends_the_transport() {
    let dir = tree("escape-casa");
    let (a, _b) = crossed(&dir).await;
    back(&a);
    settle().await;
    // Escape: a referência fecha sem sítio.
    LANDS.take();
    settle().await;
    again(&a).await;
    settle().await;
    assert_eq!(ghosts(), (1, 1), "desistido, já não volta a atravessar");
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.drop_carry_of(ID))));
    settle().await;
    assert!(!dir.join("apontada/nota.txt").exists());
    let _ = std::fs::remove_dir_all(dir);
}
