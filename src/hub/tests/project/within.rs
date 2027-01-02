//! Um ficheiro do nó mostrado no HDMI, arrastado lá dentro com o rato de quem o mostra, e largado numa
//! porta: portátil | vizinho | HDMI (nó). As portas são as da grelha de quem mostra.
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::time::sleep;

use super::order::row;
use super::*;
use crate::appwindow::system::Moved;
use crate::hub::tests::edgedrop::tree;
use crate::screen::viewer;
use crate::wire::frames::{BUTTON, POINTER};

/// O portátil mostra o nó no HDMI, com a janela aberta, e cada um guarda na sua pasta.
pub(super) async fn within(dir: &Path) -> (Computer, Computer, Computer) {
    let (a, shown, neighbour) = row().await;
    for (computer, name) in [(&a, "a"), (&shown, "no"), (&neighbour, "vizinho")] {
        let (own, id) = (dir.join(name), computer.node.id.clone());
        std::fs::create_dir_all(own.join("downloads")).unwrap();
        look(computer, move |hub| {
            hub.peers.values().for_each(|peer| peer.clip.inbound.move_to(&own));
            hub.dir = own;
            drop(id);
        })
        .await;
    }
    look(&a, |hub| hub.peers.get_mut(BESIDE).unwrap().node.name = "Homex".into()).await;
    look(&shown, |hub| {
        let peer = hub.peers.get_mut(ID).unwrap();
        peer.node.clipboard_files = true;
        peer.clip.inbound.agree(&peer.node);
        peer.usage.shown_projected = true;
        peer.showing = Some(Task::spawn(std::future::pending()));
    })
    .await;
    let (screen, keep) = viewer::Screen::blank();
    std::mem::forget(keep);
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    look(&a, |hub| hub.tick()).await;
    settle().await;
    (a, shown, neighbour)
}

pub(super) fn mouse(a: &Computer, kind: u8, data: Vec<u8>) {
    let _ = a.events.send(Event::Viewer(viewer::Event::Frame { node: ID.into(), kind, data }));
}

pub(super) fn point(a: &Computer, x: u16) {
    mouse(a, POINTER, [x.to_be_bytes(), 32768u16.to_be_bytes()].concat());
}

pub(super) fn button(a: &Computer, down: bool) {
    mouse(a, BUTTON, vec![1, 16, u8::from(down)]);
}

/// Com o rato de `a`: pega a meio do ecrã e larga em `to`.
pub(super) async fn drag(a: &Computer, to: u16) {
    point(a, 32768);
    button(a, true);
    point(a, to);
    button(a, false);
    settle().await;
}

pub(super) fn dropped(shown: &Computer, side: Side, dir: &Path) {
    let _ = shown.events.send(Event::Window(Moved::Files { side, paths: vec![dir.join("enviar/nota.txt")] }));
}

async fn doors(shown: &Computer) -> Vec<(Side, String)> {
    look(shown, |hub| hub.doors().into_iter().map(|door| (door.side, door.name)).collect()).await
}

pub(super) async fn arrives(path: PathBuf) -> bool {
    for _ in 0..100 {
        if path.exists() {
            return true;
        }
        sleep(Duration::from_millis(20)).await;
    }
    false
}

pub(super) fn at(dir: &Path, who: &str) -> PathBuf {
    dir.join(who).join("downloads/nota.txt")
}

#[tokio::test]
async fn the_doors_are_those_of_the_grid_of_who_shows_it_and_only_for_his_mouse() {
    let dir = tree("dentro-portas");
    let (a, shown, _neighbour) = within(&dir).await;
    assert!(doors(&shown).await.is_empty(), "ninguém de lá mexe: nada muda para quem está sentado aqui");
    point(&a, 32768);
    settle().await;
    assert_eq!(doors(&shown).await, [(Side::Left, "Homex".to_string())], "à direita do HDMI não há nada");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn dropped_on_the_door_it_goes_through_who_shows_it_to_the_next_computer() {
    let dir = tree("dentro-segue");
    let (a, shown, _neighbour) = within(&dir).await;
    drag(&a, 500).await;
    dropped(&shown, Side::Left, &dir);
    assert!(arrives(at(&dir, "vizinho")).await, "o destino não está ligado ao nó: quem mostra é que passa");
    assert_eq!(std::fs::read_to_string(at(&dir, "vizinho")).unwrap(), "nova");
    assert!(!at(&dir, "a").exists(), "só passa por ele, não fica");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn beside_a_monitor_of_who_shows_it_the_file_stays_with_him() {
    let dir = tree("dentro-casa");
    let (a, shown, _neighbour) = within(&dir).await;
    look(&a, |hub| {
        hub.peers.get_mut(BESIDE).unwrap().node.enabled = false;
        hub.tick();
    })
    .await;
    settle().await;
    drag(&a, 500).await;
    assert_eq!(doors(&shown).await, [(Side::Left, "a".to_string())]);
    dropped(&shown, Side::Left, &dir);
    assert!(arrives(at(&dir, "a")).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_node_cannot_say_it_was_dropped_without_a_drag_of_this_mouse() {
    let dir = tree("dentro-mentira");
    let (a, shown, _neighbour) = within(&dir).await;
    // Só mexe; depois um arrasto que acabou na outra ponta; e um clique parado junto à borda.
    point(&a, 500);
    settle().await;
    dropped(&shown, Side::Left, &dir);
    settle().await;
    drag(&a, 65000).await;
    dropped(&shown, Side::Left, &dir);
    settle().await;
    point(&a, 500);
    button(&a, true);
    button(&a, false);
    settle().await;
    dropped(&shown, Side::Left, &dir);
    sleep(Duration::from_millis(300)).await;
    assert!(!at(&dir, "vizinho").exists() && !at(&dir, "a").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_version_that_does_not_know_it_is_told_nothing() {
    let dir = tree("dentro-antiga");
    let (a, shown, _neighbour) = within(&dir).await;
    look(&shown, |hub| hub.drop_carry_of(ID)).await;
    look(&a, |hub| {
        hub.drop_carry_of(ID);
        hub.peers.get_mut(ID).unwrap().greeting.as_mut().unwrap().can.shown_ways = false;
        hub.tick();
    })
    .await;
    drag(&a, 500).await;
    assert!(doors(&shown).await.is_empty());
    dropped(&shown, Side::Left, &dir);
    sleep(Duration::from_millis(200)).await;
    assert!(!at(&dir, "vizinho").exists() && !at(&dir, "a").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn when_the_projection_stops_the_doors_go() {
    let dir = tree("dentro-para");
    let (a, shown, _neighbour) = within(&dir).await;
    point(&a, 32768);
    settle().await;
    assert_eq!(doors(&shown).await.len(), 1);
    look(&a, |hub| hub.unproject_node(ID)).await;
    settle().await;
    assert!(doors(&shown).await.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}
