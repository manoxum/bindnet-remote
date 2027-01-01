//! O que conta como largar na porta, dentro da janela que mostra um nó, e o que acontece aos lotes que
//! não podem seguir. Cada ecrã tem aqui 1000 por 1000: a porta vai de 380 a 620, com 120 de fundo.
use std::path::Path;
use std::time::Duration;

use tokio::time::sleep;

use super::within::{arrives, at, button, drag, dropped, mouse, within};
use super::*;
use crate::appwindow::system::Moved;
use crate::dropzone::Spot;
use crate::hub::tests::edgedrop::tree;
use crate::input::keys;
use crate::wire::frames::{KEY, POINTER};

/// Carrega no primeiro ponto, passa pelos outros e larga no último (em píxeis).
async fn along(a: &Computer, points: &[(u32, u32)]) {
    for (turn, (x, y)) in points.iter().enumerate() {
        let [x, y] = [x, y].map(|part| (part * 65535 / 1000) as u16);
        mouse(a, POINTER, [x.to_be_bytes(), y.to_be_bytes()].concat());
        if turn == 0 {
            button(a, true);
        }
    }
    button(a, false);
    settle().await;
}

/// O nó diz que se largou na porta da esquerda: chegou alguma coisa a alguém?
async fn taken(shown: &Computer, dir: &Path) -> bool {
    dropped(shown, Side::Left, dir);
    sleep(Duration::from_millis(300)).await;
    at(dir, "vizinho").exists() || at(dir, "a").exists()
}

#[tokio::test]
async fn a_scroll_bar_beside_the_border_gives_no_files() {
    let dir = tree("zona-barra");
    let (a, shown, _neighbour) = within(&dir).await;
    along(&a, &[(5, 100), (8, 300), (5, 500)]).await;
    assert!(!taken(&shown, &dir).await, "andou sempre encostada à borda, e parou a meio dela");
    along(&a, &[(5, 400), (300, 450), (5, 500)]).await;
    assert!(!taken(&shown, &dir).await, "começou dentro da porta");
    along(&a, &[(500, 500), (200, 500)]).await;
    assert!(!taken(&shown, &dir).await, "perto da borda, mas fora da porta");
    along(&a, &[(500, 500), (5, 200)]).await;
    assert!(!taken(&shown, &dir).await, "na borda, mas longe da porta");
    along(&a, &[(30, 100), (35, 300), (60, 500)]).await;
    assert!(!taken(&shown, &dir).await, "a mão desviou-se, mas a barra é a mesma");
    along(&a, &[(20, 100), (200, 300), (60, 500)]).await;
    assert!(taken(&shown, &dir).await, "um ícone pegado pela ponta, levado por dentro até à porta");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_icon_of_the_first_column_may_go_straight_to_the_door() {
    let dir = tree("zona-icone");
    let (a, shown, _neighbour) = within(&dir).await;
    along(&a, &[(42, 100), (42, 300), (42, 500)]).await;
    assert!(taken(&shown, &dir).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn escape_gives_up_the_drag() {
    let dir = tree("zona-esc");
    let (a, shown, _neighbour) = within(&dir).await;
    let point = |x: u32| mouse(&a, POINTER, [((x * 65535 / 1000) as u16).to_be_bytes(), 32768u16.to_be_bytes()].concat());
    point(500);
    button(&a, true);
    point(300);
    mouse(&a, KEY, [&keys::ESCAPE.to_be_bytes()[..], &[1]].concat());
    point(5);
    button(&a, false);
    settle().await;
    assert!(!taken(&shown, &dir).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn in_a_corner_the_node_does_not_choose_the_side() {
    let dir = tree("zona-canto");
    let (a, shown, _neighbour) = within(&dir).await;
    for corner in [(3, 3), (8, 3), (3, 8), (3, 997), (100, 60)] {
        along(&a, &[(500, 500), corner]).await;
        assert!(!taken(&shown, &dir).await, "{corner:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn what_the_next_computer_refuses_stays_here_and_is_not_lost() {
    let dir = tree("zona-recusa");
    let (a, shown, neighbour) = within(&dir).await;
    std::fs::write(dir.join("enviar/vazio.txt"), "").unwrap();
    // Desligou-o agora: quem mostra ainda não o sabe.
    look(&neighbour, |hub| hub.peers.values().for_each(|peer| peer.clip.inbound.revoke())).await;
    drag(&a, 500).await;
    let paths = ["nota.txt", "vazio.txt"].map(|name| dir.join("enviar").join(name)).to_vec();
    let _ = shown.events.send(Event::Window(Moved::Files { side: Side::Left, paths }));
    assert!(arrives(at(&dir, "a")).await);
    assert_eq!(std::fs::read_to_string(at(&dir, "a")).unwrap(), "nova");
    assert!(arrives(dir.join("a/downloads/vazio.txt")).await);
    assert!(!at(&dir, "vizinho").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_second_batch_does_not_take_the_place_of_the_first() {
    let dir = tree("zona-dois");
    let (a, shown, _neighbour) = within(&dir).await;
    for (batch, into) in [(1, "um"), (2, "dois")] {
        let into = dir.join(into);
        std::fs::create_dir_all(&into).unwrap();
        look(&a, move |hub| {
            hub.peers[ID].clip.inbound.expect(batch, false);
            hub.carry.awaits(ID, batch, Spot::Folder(Some(into)));
        })
        .await;
    }
    for batch in [1, 2] {
        let file = dir.join("enviar/nota.txt");
        assert!(look(&shown, move |hub| hub.carry_files(ID, vec![file], batch)).await);
    }
    assert!(arrives(dir.join("um/nota.txt")).await && arrives(dir.join("dois/nota.txt")).await);
    let _ = std::fs::remove_dir_all(dir);
}
