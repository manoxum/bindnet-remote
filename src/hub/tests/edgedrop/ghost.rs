//! A travessia por referência: nada se envia antes de se largar, e vai para a pasta apontada.
use std::path::Path;
use std::time::Duration;

use tokio::time::sleep;

use super::*;
use crate::dragout::DELIVERED;
use crate::dropzone::{ASKED, Aim, GHOSTS, PREVIEWS, SPOT, Spot, TAKES};

/// `a` arrasta, o arrasto é apanhado e o rato passa para `b`, onde aparece a referência.
pub(super) async fn crossed(dir: &Path) -> (Computer, Computer) {
    TAKES.set(true);
    let (a, b) = ready(dir, true).await;
    std::fs::create_dir_all(dir.join("apontada")).unwrap();
    SPOT.set(Spot::Folder(Some(dir.join("apontada"))));
    DROPPED.set(vec![dir.join("enviar/pasta"), dir.join("enviar/nota.txt")]);
    held(&a);
    settle().await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    held(&a);
    // Mais do que o tempo em que um largar ainda não conta.
    sleep(Duration::from_millis(400)).await;
    (a, b)
}

#[tokio::test]
async fn nothing_goes_before_the_drop_and_then_lands_where_pointed() {
    let dir = tree("referencia");
    let (a, _b) = crossed(&dir).await;
    assert!(SHOWN.with_borrow(|all| all[0].take));
    assert!(GHOSTS.with_borrow(|all| matches!(&all[..], [(label, false)] if label.starts_with("pasta/ (+1) · "))));
    assert!(!dir.join("apontada/nota.txt").exists() && !dir.join("apontada/pasta").exists());
    a.input(Input::Button(272, false));
    assert!(arrives(&dir.join("apontada/pasta/dentro")).await);
    assert!(arrives(&dir.join("apontada/nota.txt")).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn coming_back_needs_no_permission_to_be_controlled() {
    // Quem só controla nunca pede ao sistema para ser controlado: o arrasto de volta vale na mesma.
    let dir = tree("so-controla");
    let (a, _b) = super::guard::dragging_there(&dir, true, false).await;
    assert!(GHOSTS.with_borrow(|all| all.len() == 1));
    sleep(Duration::from_millis(400)).await;
    a.input(Input::Button(272, false));
    assert!(arrives(&dir.join("apontada/nota.txt")).await);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn dropped_on_an_application_it_is_saved_and_then_dragged_from_there() {
    let dir = tree("aplicacao");
    let (a, b) = crossed(&dir).await;
    let store = dir.clone();
    let _ = b.events.send(Event::Look(Box::new(move |hub| hub.dir = store)));
    SPOT.set(Spot::App(Aim { window: 7, x: 0, y: 0, since: std::time::Instant::now(), local: false, shows: None }));
    a.input(Input::Button(272, false));
    assert!(arrives(&dir.join("downloads/pasta/dentro")).await);
    sleep(Duration::from_millis(200)).await;
    let dragged = DELIVERED.with_borrow(Clone::clone);
    assert!(dragged.len() == 1 && dragged[0].contains(&dir.join("downloads/nota (2).txt")), "{dragged:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_application_gets_nothing_without_the_permission_to_act_here() {
    let dir = tree("sem-licenca");
    let (a, b) = crossed(&dir).await;
    SPOT.set(Spot::App(Aim { window: 7, x: 0, y: 0, since: std::time::Instant::now(), local: false, shows: None }));
    a.input(Input::Button(272, false));
    assert!(arrives(&dir.join("downloads/pasta/dentro")).await);
    let _ = b.events.send(Event::Look(Box::new(|hub| {
        hub.ready = false;
        let aim = Aim { window: 7, x: 0, y: 0, since: std::time::Instant::now(), local: false, shows: None };
        DELIVERED.with_borrow_mut(Vec::clear);
        hub.deliver(Some((ID.into(), aim, vec!["x".into()])));
    })));
    sleep(Duration::from_millis(200)).await;
    assert!(DELIVERED.with_borrow(Vec::is_empty));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_cancelled_capture_gives_up_without_sending() {
    let dir = tree("desiste");
    let (a, _b) = crossed(&dir).await;
    a.input(Input::Deactivated);
    settle().await;
    a.input(Input::Button(272, false));
    sleep(Duration::from_millis(200)).await;
    assert!(!dir.join("apontada/nota.txt").exists() && !dir.join("apontada/pasta").exists());
    let _ = std::fs::remove_dir_all(dir);
}

/// Largado já com o rato fora, mas antes de a referência lá estar: sem isto o sistema daqui ficava
/// a julgar o botão premido, e a borda deixava de levar o rato.
#[tokio::test]
async fn released_before_the_reference_is_there_lets_go_of_the_button_here() {
    TAKES.set(true);
    let dir = tree("largou-cedo");
    let (a, _b) = ready(&dir, true).await;
    DROPPED.set(vec![dir.join("enviar/nota.txt")]);
    held(&a);
    settle().await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Button(272, false));
    settle().await;
    assert_eq!(crate::dropzone::RELEASED.get(), 1);
    assert!(GHOSTS.with_borrow(Vec::is_empty));
    let _ = std::fs::remove_dir_all(dir);
}

/// `a` controla `b`, pega num ficheiro lá e empurra de volta: `b` apanha o arrasto sem ninguém lho dizer.
#[tokio::test]
async fn dragging_back_to_the_door_on_the_controlled_side_catches_the_drag() {
    TAKES.set(true);
    let dir = tree("remoto");
    let (a, b) = ready(&dir, true).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Button(272, true));
    DROPPED.set(vec![dir.join("enviar/nota.txt")]);
    a.input(Input::Motion(600.0, 0.0));
    settle().await;
    assert!(ASKED.with_borrow(|all| !all.contains(&Side::Left)), "longe da borda não se pergunta nada");
    a.input(Input::Motion(-5000.0, 0.0));
    settle().await;
    // No Windows quem injeta o rato avisa da borda sozinho: ali o centro não pergunta.
    assert_eq!(ASKED.with_borrow(|all| all.iter().filter(|side| **side == Side::Left).count()), usize::from(cfg!(target_os = "linux")));
    let _ = b.events.send(Event::Window(Moved::Held(Side::Left)));
    settle().await;
    let shown = SHOWN.with_borrow(Clone::clone);
    assert!(shown.len() == 1 && shown[0].take, "{shown:?}");
}

/// A miniatura só sai daqui depois de a referência estar do outro lado, e uma vez.
#[tokio::test]
async fn the_thumbnail_follows_the_reference_once() {
    let dir = tree("miniatura");
    TAKES.set(true);
    let (a, b) = ready(&dir, true).await;
    DROPPED.set(vec![dir.join("enviar/nota.txt")]);
    held(&a);
    settle().await;
    sleep(Duration::from_millis(100)).await;
    assert_eq!(PREVIEWS.get(), 0, "antes de atravessar nada sai");
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    held(&a);
    sleep(Duration::from_millis(400)).await;
    assert_eq!(PREVIEWS.get(), 1);
    drop(b);
}
