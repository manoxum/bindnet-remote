//! Com um GNOME à parte (nunca o da pessoa): a extensão verdadeira, este módulo, o arrasto até à
//! borda, a captura só da janela e um clique nela. Precisa de um guião de fora que monte
//! essa sessão (D-Bus, PipeWire e `gnome-shell --headless` próprios) e arraste a janela.
use std::time::Duration;

use super::*;
use crate::appwindow::origin::Gesture;
use crate::wire::frames::Side;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "pede um gnome-shell à parte, montado de fora"]
async fn a_dragged_window_is_captured_and_clicked() {
    let folder = std::path::PathBuf::from(std::env::var_os("BINDNET_ISOLATED").expect("só dentro do ensaio"));
    // Diz onde está a autorização, como faz o agente ao arrancar.
    let _host = crate::input::Host::new(folder.clone());
    let mut moved = start();
    targets([Side::Right]);
    std::fs::write(folder.join("ready"), "").unwrap();
    let mut next = tokio::time::timeout(Duration::from_secs(40), moved.recv()).await.expect("sem arrasto").unwrap();
    if matches!(next, Moved::Started { .. }) {
        next = tokio::time::timeout(Duration::from_secs(40), moved.recv()).await.expect("sem largada").unwrap();
    }
    let Moved::Dropped { window, sides, .. } = next else { panic!("{next:?}") };
    assert_eq!(sides, [Side::Right]);
    let mut target = Target::new(window);
    let mark = Mark::new(window, "ensaio");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let seen = picture(window).expect("sem imagem");
    println!("ISOLATED picture {}x{} {:?}", seen.width, seen.height, seen.title);
    let line = format!("{} ! videoconvert ! pngenc snapshot=true ! filesink location={}", seen.element, folder.join("window.png").display());
    let status = std::process::Command::new("timeout").args(["10", "gst-launch-1.0", "-q"]).args(line.split_whitespace()).status().unwrap();
    println!("ISOLATED gst {status}");
    let point = target.take(Gesture::Point(0.5, 0.5)).expect("fora do ecrã");
    let click = target.take(Gesture::Button(272, true));
    let key = target.take(Gesture::Key(30, true));
    std::fs::write(folder.join("act"), format!("{point:?} {click:?} {key:?}")).unwrap();
    println!("ISOLATED acts {point:?} {click:?} {key:?}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    target.resize(900, 420);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let resized = picture(window).expect("perdeu-se ao redimensionar");
    println!("ISOLATED resized {}x{}", resized.width, resized.height);
    assert_eq!((resized.width, resized.height), (900, 420));
    drop(mark);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(picture(window).is_none());
}
