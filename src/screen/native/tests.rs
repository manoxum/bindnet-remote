//! O visor próprio contra o servidor local verdadeiro. Abre uma janela: só num GNOME à parte.
use std::time::Duration;

use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;

use crate::screen::viewer::{Event, Viewer};
use crate::wire::frames::{VIEW, VIEW_INFO};

fn passes(cases: &str) {
    let ran = std::process::Command::new(super::PYTHON).args(["-I", "-c", cases]).output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
}

/// As esperas e as teclas de um pedido de UAC, sem janelas: os mesmos casos da janela do Windows.
#[test]
fn a_prompt_counts_as_in_the_windows_window() {
    passes(concat!(
        include_str!("ask/still.py"),
        include_str!("ask/hand.py"),
        include_str!("ask/ask.py"),
        include_str!("ask/words.py"),
        include_str!("ask/tests/base.py"),
        include_str!("ask/tests/count.py"),
        include_str!("ask/tests/keys.py")
    ));
}

/// O PIN escrito na janela: quando se pode, para onde vão as teclas e quando se apaga.
#[test]
fn the_pin_is_written_here_and_wiped() {
    passes(concat!(
        "DOWN, HELD, UP = range(3)\nTHEIRS, OURS, LEAVES = range(3)\n",
        include_str!("bolt/latch.py"),
        include_str!("bolt/words.py"),
        include_str!("bolt/tests/pure.py")
    ));
}

/// As partes correm todas juntas: um nome repetido noutra mudava-lhe o valor sem se dar por isso.
#[test]
fn no_part_takes_a_name_from_another() {
    let mut names = std::collections::BTreeSet::new();
    for line in super::SCRIPT.lines().filter(|line| line.starts_with(|first: char| first.is_ascii_uppercase())) {
        let Some((found, _)) = line.split_once(" = ") else { continue };
        for name in found.split(", ").filter(|name| name.chars().all(|one| one.is_ascii_uppercase() || one == '_')) {
            // O endereço parte-se em duas linhas.
            assert!(names.insert(name) || matches!(name, "TITLE" | "MONITOR"), "{name} repete-se");
        }
    }
    assert!(names.len() > 50);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "abre uma janela: só num gnome-shell à parte"]
async fn the_native_viewer_talks_to_the_local_server() {
    assert!(std::env::var_os("BINDNET_ISOLATED").is_some(), "só dentro do ensaio");
    let (events, mut happened) = unbounded_channel();
    let viewer = Viewer::start(events, |address| {
        assert!(super::open(address, |_| panic!("o visor próprio desistiu")));
        Ok(())
    })
    .await
    .unwrap();
    viewer.open_shared("nó", "Janela").unwrap();
    let mut next = async || timeout(Duration::from_secs(15), happened.recv()).await.expect("sem resposta").unwrap();
    let Event::Opened { screen, .. } = next().await else { panic!("não abriu") };
    let Event::Frame { kind, data, .. } = next().await else { panic!("não pediu a imagem") };
    assert_eq!(kind, VIEW);
    assert!(String::from_utf8_lossy(&data).contains("\"extend\": false"));
    screen.send(VIEW_INFO, br#"{"close":true}"#);
    while !matches!(next().await, Event::Closed { .. }) {}
}

/// «Projetar neste monitor»: o visor abre em ecrã inteiro; sem esse monitor aqui, cai no principal.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "abre uma janela: só num gnome-shell à parte"]
async fn the_native_viewer_projects_on_a_monitor() {
    assert!(std::env::var_os("BINDNET_ISOLATED").is_some(), "só dentro do ensaio");
    let (events, mut happened) = unbounded_channel();
    let viewer = Viewer::start(events, |address| {
        assert!(super::open(address, |_| panic!("o visor próprio desistiu")));
        Ok(())
    })
    .await
    .unwrap();
    viewer.open_projected("nó", "Janela", "Virtual-1").unwrap();
    let mut next = async || timeout(Duration::from_secs(15), happened.recv()).await.expect("sem resposta").unwrap();
    let Event::Opened { screen, .. } = next().await else { panic!("não abriu") };
    let Event::Frame { kind, .. } = next().await else { panic!("não pediu a imagem") };
    assert_eq!(kind, VIEW);
    screen.send(VIEW_INFO, br#"{"close":true}"#);
    while !matches!(next().await, Event::Closed { .. }) {}
}
