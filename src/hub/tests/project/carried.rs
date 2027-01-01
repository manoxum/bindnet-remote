//! Um ficheiro levado pelas portas até ao monitor que mostra um nó: portátil | vizinho | HDMI (nó).
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tokio::time::sleep;

use super::order::row;
use super::*;
use crate::appwindow::doors::WAYS;
use crate::appwindow::protocol::VIEWER_MARK;
use crate::appwindow::system::Moved;
use crate::dragout::DELIVERED;
use crate::dropzone::{Aim, DROPPED, GHOSTS, SPOT, Spot, TAKES};
use crate::screen::viewer;

fn held(a: &Computer) {
    let _ = a.events.send(Event::Window(Moved::Held(Side::Right)));
}

/// `b` guarda em `dir` o que lhe chega de `a`.
async fn keeps(b: &Computer, node: &'static str, dir: &Path) {
    let dir = dir.to_path_buf();
    look(b, move |hub| {
        hub.peers[node].clip.inbound.move_to(&dir);
        hub.dir = dir;
    })
    .await;
}

/// Apanha `enviar/nota.txt` na borda direita do portátil e passa com ele para o vizinho.
async fn carry(a: &Computer, dir: &Path) {
    TAKES.set(true);
    DROPPED.set(vec![dir.join("enviar/nota.txt")]);
    held(a);
    settle().await;
    a.input(Input::Activated { side: Side::Right, x: 1919.0, y: 500.0 });
    held(a);
    sleep(Duration::from_millis(400)).await;
}

/// As portas que o computador onde a referência está mostra.
fn ways() -> Vec<(Side, String)> {
    WAYS.with_borrow(|all| all.iter().map(|door| (door.side, door.name.clone())).collect())
}

/// Quanto demorou a aparecer, até 3 s.
async fn arrives(path: PathBuf) -> Option<Duration> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        if path.exists() {
            return Some(start.elapsed());
        }
        sleep(Duration::from_millis(5)).await;
    }
    None
}

#[tokio::test]
async fn dropped_on_the_monitor_that_shows_a_node_it_goes_straight_to_it() {
    let dir = crate::hub::tests::edgedrop::tree("projetado");
    let (a, shown, _neighbour) = row().await;
    keeps(&shown, ID, &dir).await;
    let (screen, _shown) = viewer::Screen::blank();
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    carry(&a, &dir).await;
    assert_eq!(ways(), [(Side::Left, "a".into()), (Side::Right, "nó".into())], "à direita está o monitor que mostra o nó");
    // Atravessa o vizinho todo e chega ao HDMI, ainda com o botão premido.
    a.input(Input::Motion(2000.0, 0.0));
    settle().await;
    assert!(GHOSTS.with_borrow(|all| all.last().is_some_and(|ghost| ghost.1)), "a referência segue o rato no HDMI");
    let shows = Aim::shown_by(&format!("{VIEWER_MARK}nó"));
    // `local: false`, como o Windows o diz sempre; no GNOME já vem certo.
    SPOT.set(Spot::App(Aim { window: 7, x: 0, y: 0, since: Instant::now(), local: false, shows }));
    crate::dropzone::land();
    let took = arrives(dir.join("downloads/nota (2).txt")).await;
    assert!(took.is_some(), "tem de chegar às Transferências do nó que o monitor mostra");
    assert!(DELIVERED.with_borrow(Vec::is_empty), "sem um segundo arrasto, com o botão injetado, para a janela");
    assert!(look(&a, |hub| !hub.carrying_anything()).await, "a travessia fica limpa");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_node_that_refuses_files_gets_none_through_its_window() {
    let dir = crate::hub::tests::edgedrop::tree("projetado-nao");
    let (a, shown, _neighbour) = row().await;
    keeps(&shown, ID, &dir).await;
    let (screen, _shown) = viewer::Screen::blank();
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    look(&a, |hub| hub.peers.get_mut(ID).unwrap().node.clipboard_files = false).await;
    carry(&a, &dir).await;
    a.input(Input::Motion(2000.0, 0.0));
    settle().await;
    SPOT.set(Spot::App(Aim { window: 7, x: 0, y: 0, since: Instant::now(), local: true, shows: Some("nó".into()) }));
    crate::dropzone::land();
    sleep(Duration::from_millis(300)).await;
    assert!(!dir.join("downloads/nota (2).txt").exists());
    assert_eq!(DELIVERED.with_borrow(Vec::len), 1, "como antes: um envio pela janela, que o outro lado aceita");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn carried_through_a_neighbour_it_goes_on_to_the_next_computer() {
    let dir = crate::hub::tests::edgedrop::tree("adiante");
    std::fs::create_dir_all(dir.join("apontada")).unwrap();
    let (a, shown, _neighbour) = row().await;
    keeps(&shown, ID, &dir).await;
    // Sem projeção: portátil | vizinho | nó, cada um com o seu ecrã.
    look(&a, |hub| hub.unproject_node(ID)).await;
    monitors(&a, &["eDP-1"]);
    settle().await;
    SPOT.set(Spot::Folder(Some(dir.join("apontada"))));
    carry(&a, &dir).await;
    assert_eq!(GHOSTS.with_borrow(Vec::len), 1, "no vizinho");
    assert_eq!(ways(), [(Side::Left, "a".into()), (Side::Right, "nó".into())], "as portas do vizinho: para trás e para diante");
    a.input(Input::Motion(2000.0, 0.0));
    sleep(Duration::from_millis(400)).await;
    assert_eq!(look(&a, |hub| hub.pilot.target()).await, Some(ID.to_string()));
    assert_eq!(GHOSTS.with_borrow(Vec::len), 2, "e no seguinte");
    assert_eq!(ways().len(), 1, "daqui só se volta para o vizinho");
    assert!(!dir.join("apontada/nota.txt").exists(), "nada segue antes de se largar");
    a.input(Input::Button(272, false));
    assert!(arrives(dir.join("apontada/nota.txt")).await.is_some());
    assert!(ways().is_empty(), "largado: as portas fecham");
    let _ = std::fs::remove_dir_all(dir);
}
