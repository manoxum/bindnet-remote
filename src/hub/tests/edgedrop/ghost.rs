//! A travessia por referência: nada se envia antes de se largar, e vai para a pasta apontada.
use std::path::Path;
use std::time::Duration;

use tokio::time::sleep;

use super::*;
use crate::dropzone::{GHOSTS, SPOT, TAKES};

/// `a` arrasta, o arrasto é apanhado e o rato passa para `b`, onde aparece a referência.
pub(super) async fn crossed(dir: &Path) -> (Computer, Computer) {
    TAKES.set(true);
    let (a, b) = ready(dir, true).await;
    std::fs::create_dir_all(dir.join("apontada")).unwrap();
    SPOT.set(Some(dir.join("apontada")));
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
async fn going_back_gives_up_without_sending() {
    let dir = tree("desiste");
    let (a, _b) = crossed(&dir).await;
    a.input(Input::Deactivated);
    settle().await;
    a.input(Input::Button(272, false));
    sleep(Duration::from_millis(200)).await;
    assert!(!dir.join("apontada/nota.txt").exists() && !dir.join("apontada/pasta").exists());
    let _ = std::fs::remove_dir_all(dir);
}
