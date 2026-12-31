//! Ida, volta e ida sem largar: o que se leva continua na mão, e só ao largar se decide.
use std::time::Duration;

use tokio::time::sleep;

use super::ghost::crossed;
use super::*;
use crate::dropzone::{DROPPED, GHOSTS, LANDS, SPOT, Spot, TAKES};

fn back(a: &Computer) {
    a.input(Input::Motion(-5000.0, 0.0));
}

fn again(a: &Computer) {
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    held(a);
}

/// Quantas referências seguiram o ponteiro daqui (`local`) e quantas se mostraram no outro.
fn ghosts() -> (usize, usize) {
    GHOSTS.with_borrow(|all| (all.iter().filter(|ghost| ghost.1).count(), all.iter().filter(|ghost| !ghost.1).count()))
}

#[tokio::test]
async fn there_and_back_and_there_again_still_delivers() {
    let dir = tree("vaivem");
    let (a, _b) = crossed(&dir).await;
    for turn in 1..=2 {
        back(&a);
        settle().await;
        assert_eq!(ghosts(), (turn, turn), "em casa continua na mão, lá desaparece");
        again(&a);
        settle().await;
        assert_eq!(ghosts(), (turn, turn + 1));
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
    settle().await;
    SPOT.set(Spot::Folder(Some(dir.join("aqui"))));
    crate::dropzone::land();
    assert!(arrives(&dir.join("aqui/pasta/dentro")).await);
    again(&a);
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
    again(&a);
    settle().await;
    assert_eq!(ghosts(), (1, 1), "desistido, já não volta a atravessar");
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.drop_carry_of(ID))));
    settle().await;
    assert!(!dir.join("apontada/nota.txt").exists());
    let _ = std::fs::remove_dir_all(dir);
}

/// Qualquer tipo atravessa: binário, sem miniatura, grande e aberto por outro programa.
#[tokio::test]
async fn a_large_database_held_open_by_another_program_crosses_whole() {
    let dir = tree("base");
    let bytes: Vec<u8> = (0..6_000_000_u32).map(|at| (at % 251) as u8).collect();
    TAKES.set(true);
    let (a, _b) = ready(&dir, true).await;
    std::fs::create_dir_all(dir.join("apontada")).unwrap();
    std::fs::write(dir.join("enviar/dados.db"), &bytes).unwrap();
    let _open = std::fs::OpenOptions::new().append(true).open(dir.join("enviar/dados.db")).unwrap();
    SPOT.set(Spot::Folder(Some(dir.join("apontada"))));
    DROPPED.set(vec![dir.join("enviar/dados.db")]);
    held(&a);
    settle().await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    held(&a);
    sleep(Duration::from_millis(400)).await;
    a.input(Input::Button(272, false));
    for _ in 0..10 {
        if arrives(&dir.join("apontada/dados.db")).await {
            break;
        }
    }
    assert!(std::fs::read(dir.join("apontada/dados.db")).unwrap() == bytes, "os bytes chegam todos e iguais");
    let _ = std::fs::remove_dir_all(dir);
}
