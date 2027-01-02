//! Um ficheiro do nó mostrado no HDMI, levado com o rato para fora da janela: portátil | vizinho | HDMI (nó).
use std::path::Path;
use std::time::{Duration, Instant};

use tokio::time::sleep;

use super::within::{arrives, at, button, mouse, point, within};
use super::*;
use crate::appwindow::protocol::VIEWER_MARK;
use crate::appwindow::system::Moved;
use crate::dropzone::{Aim, DROPPED, GHOSTS, SPOT, Spot, TAKES, land};
use crate::hub::tests::edgedrop::tree;

/// Pega num ficheiro lá dentro e leva-o até à porta da esquerda.
fn pull(a: &Computer, dir: &Path) {
    TAKES.set(true);
    DROPPED.set(vec![dir.join("enviar/nota.txt")]);
    point(a, 32768);
    button(a, true);
    point(a, 300);
}

/// O nó dá pelo arrasto encostado à porta, e apanha-o.
fn caught(shown: &Computer) {
    let _ = shown.events.send(Event::Window(Moved::Held(Side::Left)));
}

/// Empurra a borda do HDMI; a extensão confirma que há um botão premido, se se lhe perguntar.
fn push(a: &Computer) {
    a.input(Input::Activated { side: Side::Left, x: 1920.0, y: 500.0 });
    let _ = a.events.send(Event::Window(Moved::Held(Side::Left)));
}

/// Quantas referências seguiram o ponteiro daqui, e quantas se mostraram noutro computador.
fn ghosts() -> (usize, usize) {
    GHOSTS.with_borrow(|all| (all.iter().filter(|ghost| ghost.1).count(), all.iter().filter(|ghost| !ghost.1).count()))
}

async fn clean(computers: &[&Computer]) -> bool {
    settle().await;
    for computer in computers {
        if !look(computer, |hub| !hub.carrying_anything()).await {
            return false;
        }
    }
    true
}

async fn target(a: &Computer) -> Option<String> {
    look(a, |hub| hub.pilot.target()).await
}

/// A janela do nó, debaixo do ponteiro.
fn over_the_window() {
    SPOT.set(Spot::App(Aim { window: 7, x: 0, y: 0, since: Instant::now(), local: true, shows: Aim::shown_by(&format!("{VIEWER_MARK}nó")) }));
}

fn pointed(dir: &Path) {
    std::fs::create_dir_all(dir.join("apontada")).unwrap();
    SPOT.set(Spot::Folder(Some(dir.join("apontada"))));
}

fn nothing_sent(dir: &Path) -> bool {
    !at(dir, "vizinho").exists() && !at(dir, "a").exists() && !dir.join("apontada/nota.txt").exists() && !dir.join("no/downloads/nota.txt").exists()
}

#[tokio::test]
async fn the_file_follows_the_mouse_to_the_next_computer_and_lands_where_it_points() {
    for push_first in [false, true] {
        let dir = tree(&format!("fora-vizinho-{push_first}"));
        GHOSTS.with_borrow_mut(Vec::clear);
        let (a, shown, neighbour) = within(&dir).await;
        pointed(&dir);
        pull(&a, &dir);
        settle().await;
        if push_first {
            push(&a);
            settle().await;
            assert_eq!(target(&a).await, None, "sem o nó dizer que são ficheiros, o rato fica");
        }
        caught(&shown);
        settle().await;
        assert_eq!(ghosts(), (1, 0), "segue o ponteiro daqui");
        push(&a);
        sleep(Duration::from_millis(400)).await;
        assert_eq!(target(&a).await, Some(BESIDE.to_string()));
        assert_eq!(ghosts(), (1, 1), "e depois no vizinho");
        assert!(nothing_sent(&dir), "nada sai antes de se largar");
        a.input(Input::Button(272, false));
        assert!(arrives(dir.join("apontada/nota.txt")).await);
        assert!(!at(&dir, "a").exists() && !at(&dir, "vizinho").exists());
        assert!(clean(&[&a, &shown, &neighbour]).await);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[tokio::test]
async fn carried_on_to_a_monitor_here_it_lands_here() {
    let dir = tree("fora-casa");
    let (a, shown, neighbour) = within(&dir).await;
    pointed(&dir);
    pull(&a, &dir);
    settle().await;
    caught(&shown);
    settle().await;
    push(&a);
    sleep(Duration::from_millis(400)).await;
    // Atravessa o vizinho e chega ao portátil.
    a.input(Input::Motion(-2000.0, 0.0));
    sleep(Duration::from_millis(400)).await;
    assert_eq!(ghosts(), (2, 1));
    land();
    assert!(arrives(dir.join("apontada/nota.txt")).await);
    assert!(clean(&[&a, &shown, &neighbour]).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn in_monitors_side_by_side_it_lands_where_the_mouse_really_is() {
    // O rato passa sem ninguém o dizer: nenhuma borda é empurrada.
    let dir = tree("fora-encostado");
    let (a, shown, neighbour) = within(&dir).await;
    pointed(&dir);
    pull(&a, &dir);
    settle().await;
    caught(&shown);
    sleep(Duration::from_millis(400)).await;
    button(&a, false);
    land();
    assert!(arrives(dir.join("apontada/nota.txt")).await);
    assert!(!at(&dir, "vizinho").exists(), "não vai para o vizinho da grelha");
    assert!(clean(&[&a, &shown, &neighbour]).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn dropped_on_the_door_it_goes_to_the_next_computer_as_before() {
    for before_the_answer in [false, true] {
        let dir = tree(&format!("fora-porta-{before_the_answer}"));
        let (a, shown, neighbour) = within(&dir).await;
        over_the_window();
        pull(&a, &dir);
        settle().await;
        if before_the_answer {
            button(&a, false);
            settle().await;
            look(&shown, |hub| hub.caught(ID.into(), DROPPED.with_borrow(Clone::clone))).await;
        } else {
            caught(&shown);
            sleep(Duration::from_millis(400)).await;
            button(&a, false);
            land();
        }
        assert!(arrives(at(&dir, "vizinho")).await);
        assert!(clean(&[&a, &shown, &neighbour]).await);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[tokio::test]
async fn back_inside_escape_or_a_node_that_gives_up_send_nothing() {
    for way in 0..3 {
        let dir = tree(&format!("fora-desiste-{way}"));
        let (a, shown, neighbour) = within(&dir).await;
        over_the_window();
        pull(&a, &dir);
        settle().await;
        caught(&shown);
        settle().await;
        if way == 0 {
            // De volta ao meio da janela.
            sleep(Duration::from_millis(300)).await;
            point(&a, 30000);
            button(&a, false);
            settle().await;
            land();
        } else {
            push(&a);
            sleep(Duration::from_millis(400)).await;
            if way == 1 {
                a.input(Input::Key(crate::input::keys::ESCAPE, true));
            } else {
                look(&shown, |hub| hub.drop_offer(true)).await;
                settle().await;
            }
            settle().await;
            assert!(look(&neighbour, |hub| !hub.carrying_anything()).await, "a referência sai do vizinho");
            a.input(Input::Button(272, false));
        }
        sleep(Duration::from_millis(300)).await;
        assert!(nothing_sent(&dir));
        assert!(clean(&[&a, &shown, &neighbour]).await);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[tokio::test]
async fn a_node_cannot_put_a_reference_here_without_a_drag_of_this_mouse() {
    let dir = tree("fora-mentira");
    let (a, shown, _neighbour) = within(&dir).await;
    TAKES.set(true);
    point(&a, 300);
    settle().await;
    let path = dir.join("enviar/nota.txt");
    look(&shown, move |hub| hub.caught(ID.into(), vec![path])).await;
    sleep(Duration::from_millis(200)).await;
    assert_eq!(ghosts(), (0, 0));
    assert!(clean(&[&a, &shown]).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn to_a_version_that_does_not_carry_it_the_door_still_only_takes_drops() {
    let dir = tree("fora-antiga");
    let (a, shown, _neighbour) = within(&dir).await;
    look(&shown, |hub| hub.peers.get_mut(ID).unwrap().greeting.as_mut().unwrap().can.takes_out = false).await;
    pull(&a, &dir);
    settle().await;
    caught(&shown);
    settle().await;
    assert!(clean(&[&a, &shown]).await, "não o apanha: larga-se na porta, como antes");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn after_dropping_it_elsewhere_the_mouse_leaves_by_the_same_door() {
    for through_the_door in [true, false] {
        let dir = tree(&format!("fora-solto-{through_the_door}"));
        let (a, shown, _neighbour) = within(&dir).await;
        pointed(&dir);
        pull(&a, &dir);
        if !through_the_door {
            // Sai pela borda, mas longe da porta.
            mouse(&a, crate::wire::frames::POINTER, [300u16.to_be_bytes(), 3000u16.to_be_bytes()].concat());
        }
        settle().await;
        if through_the_door {
            caught(&shown);
            settle().await;
        }
        a.input(Input::Activated { side: Side::Left, x: 1920.0, y: 500.0 });
        settle().await;
        assert_eq!(target(&a).await, Some(BESIDE.to_string()));
        // O largar fica do outro lado: a janela nunca o vê.
        a.input(Input::Button(272, false));
        settle().await;
        a.input(Input::Motion(5000.0, 0.0));
        settle().await;
        assert_eq!(target(&a).await, None);
        point(&a, 300);
        settle().await;
        a.input(Input::Activated { side: Side::Left, x: 1920.0, y: 500.0 });
        settle().await;
        assert_eq!(target(&a).await, Some(BESIDE.to_string()), "sem botão nenhum, o rato sai");
        let _ = std::fs::remove_dir_all(dir);
    }
}
