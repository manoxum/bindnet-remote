//! Largar ficheiros na borda, e levar o arrasto para o outro ecrã, com uma faixa a fingir.
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::time::sleep;

mod carry;
mod ghost;
mod guard;
mod home;
mod lean;
mod resume;

use super::*;
use crate::appwindow::system::Moved;
use crate::clipboard::files::PASTED_FILES;
use crate::dropzone::{CARRIED, DROPPED, SHOWN, UNUSED};

/// `a` controla `b`, que fica à direita e guarda em `dir`.
pub(super) async fn ready(dir: &Path, files: bool) -> (Computer, Computer) {
    let (mut a, mut b) = pair(("send", "receive")).await;
    for computer in [&mut a, &mut b] {
        computer.change(|node| node.clipboard_files = files);
    }
    settle().await;
    let dir = dir.to_path_buf();
    let _ = b.events.send(Event::Look(Box::new(move |hub| {
        hub.peers[ID].clip.inbound.move_to(&dir);
        hub.dir = dir;
    })));
    settle().await;
    (a, b)
}

pub(super) fn held(computer: &Computer) {
    let _ = computer.events.send(Event::Window(Moved::Held(Side::Right)));
}

pub(super) fn tree(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bindnet-drop-{}-{name}", std::process::id()));
    std::fs::create_dir_all(dir.join("enviar/pasta")).unwrap();
    std::fs::create_dir_all(dir.join("downloads")).unwrap();
    std::fs::write(dir.join("enviar/pasta/dentro"), "novo").unwrap();
    std::fs::write(dir.join("enviar/nota.txt"), "nova").unwrap();
    std::fs::write(dir.join("downloads/nota.txt"), "antiga").unwrap();
    dir
}

async fn arrives(path: &Path) -> bool {
    for _ in 0..100 {
        if path.exists() {
            return true;
        }
        sleep(Duration::from_millis(20)).await;
    }
    false
}

#[tokio::test]
async fn what_is_dropped_on_the_edge_lands_in_downloads() {
    let dir = tree("guarda");
    let (a, _b) = ready(&dir, true).await;
    DROPPED.set(vec![dir.join("enviar/nota.txt"), dir.join("enviar/pasta")]);
    held(&a);
    assert!(arrives(&dir.join("downloads/nota (2).txt")).await);
    assert!(arrives(&dir.join("downloads/pasta/dentro")).await);
    assert_eq!(std::fs::read_to_string(dir.join("downloads/nota.txt")).unwrap(), "antiga");
    assert_eq!(PASTED_FILES.with_borrow(Vec::len), 0, "não mexe na área de transferência");
    assert!(SHOWN.with_borrow(|all| all.len() == 1 && all[0].accepts));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn what_is_dropped_on_the_circle_goes_without_the_rat_reaching_the_edge() {
    let dir = tree("circulo");
    let (a, _b) = ready(&dir, true).await;
    let paths = vec![dir.join("enviar/pasta")];
    let _ = a.events.send(Event::Window(Moved::Files { side: Side::Right, paths }));
    assert!(arrives(&dir.join("downloads/pasta/dentro")).await);
    assert!(SHOWN.with_borrow(Vec::is_empty), "não se abre faixa nenhuma");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn without_the_switch_the_strip_says_why_and_nothing_goes() {
    let dir = tree("desligado");
    let (a, _b) = ready(&dir, false).await;
    DROPPED.set(vec![dir.join("enviar/pasta")]);
    held(&a);
    settle().await;
    assert!(SHOWN.with_borrow(|all| all.len() == 1 && !all[0].accepts && all[0].text.contains("Copiar e colar")));
    assert!(!dir.join("downloads/pasta").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_controlled_side_has_no_strip_towards_who_controls_it() {
    let dir = tree("controlado");
    let (_a, b) = ready(&dir, true).await;
    for side in [Side::Left, Side::Right] {
        let _ = b.events.send(Event::Window(Moved::Held(side)));
    }
    settle().await;
    assert!(SHOWN.with_borrow(Vec::is_empty));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_strip_says_when_the_other_side_has_the_switch_off() {
    let dir = tree("desligado-la");
    let (a, mut b) = ready(&dir, true).await;
    b.change(|node| node.clipboard_files = false);
    settle().await;
    held(&a);
    settle().await;
    assert!(SHOWN.with_borrow(|all| all.len() == 1 && !all[0].accepts && all[0].text.contains("tem «Copiar e colar ficheiros» desligado")));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_strip_nothing_entered_does_not_open_again_right_away() {
    let dir = tree("vazia");
    let (a, _b) = ready(&dir, true).await;
    UNUSED.set(true);
    held(&a);
    settle().await;
    held(&a);
    settle().await;
    assert_eq!(SHOWN.with_borrow(Vec::len), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_controllers_mouse_drags_back_to_it_without_crossing() {
    let (mut a, mut b) = pair(("both", "both")).await;
    for computer in [&mut a, &mut b] {
        computer.change(|node| node.clipboard_files = true);
    }
    settle().await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Button(272, true));
    settle().await;
    // Entrou pela esquerda de `b`: é essa a borda de volta.
    CARRIED.set(true);
    DROPPED.set(vec![PathBuf::from("/nonexistent")]);
    let _ = b.events.send(Event::Window(Moved::Held(Side::Left)));
    settle().await;
    let shown = SHOWN.with_borrow(Clone::clone);
    assert!(shown.len() == 1 && shown[0].accepts && !shown[0].carries, "{shown:?}");
}
