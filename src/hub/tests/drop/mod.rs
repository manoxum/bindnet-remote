//! Largar um ficheiro numa janela «Ver ecrã»: chega à caixa de entrada do outro.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

mod state;

use super::{Computer, ID, computers, connect, settle};
use crate::hub::{Event, files};
use crate::screen::viewer::{self, Dropped, Screen, Staged};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bindnet-largar-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Larga um ficheiro na janela 1 e devolve o caminho de passagem e a resposta à página.
fn let_go(a: &Computer, dir: &std::path::Path, window: u64) -> (PathBuf, oneshot::Receiver<Result<(), String>>) {
    let path = dir.join("passagem");
    std::fs::write(&path, b"conteudo").unwrap();
    let (answer, answered) = oneshot::channel();
    let dropped = Dropped { node: ID.into(), window, name: "a.txt".into(), file: Staged(path.clone()), answer };
    let _ = a.events.send(Event::Viewer(viewer::Event::Dropped(Box::new(dropped))));
    (path, answered)
}

#[tokio::test]
async fn a_dropped_file_reaches_the_inbox_of_the_window_node() {
    let dir = folder("ida");
    // `b` guarda na sua pasta: muda-se o recetor antes de o canal abrir.
    let (a, b) = computers(("send", "receive")).await;
    let inbox = dir.clone();
    let _ = b.events.send(Event::Look(Box::new(move |hub| {
        let peer = hub.peers.get_mut(ID).unwrap();
        peer.receiver = Arc::new(files::receiver(&peer.node, &inbox, peer.links.clone(), peer.clip.inbound.clone()));
    })));
    connect(&a, &b).await;
    settle().await;
    let (screen, mut shown) = Screen::blank();
    let _ = a.events.send(Event::Viewer(viewer::Event::Opened { node: ID.into(), window: 1, screen }));
    let key = timeout(Duration::from_secs(2), async {
        loop {
            let data = shown.recv().await.unwrap().into_data();
            if data.first() == Some(&viewer::DROP_KEY) {
                return data.len() - 1;
            }
        }
    });
    assert_eq!(key.await.unwrap(), 48);
    // Outra janela que não a aberta não envia.
    let (path, answered) = let_go(&a, &dir, 2);
    assert!(answered.await.unwrap().is_err() && !path.exists());
    let drain = tokio::spawn(async move { while shown.recv().await.is_some() {} });
    let (path, answered) = let_go(&a, &dir, 1);
    let answer = timeout(Duration::from_secs(5), answered).await.unwrap().unwrap();
    assert_eq!(answer, Ok(()));
    let arrived: Vec<_> = std::fs::read_dir(dir.join("remote-inbox")).unwrap().map(|file| file.unwrap().path()).collect();
    assert_eq!(arrived.len(), 1);
    assert_eq!(std::fs::read(&arrived[0]).unwrap(), b"conteudo");
    sleep(Duration::from_millis(50)).await;
    assert!(!path.exists());
    drain.abort();
    drop(b);
    let _ = std::fs::remove_dir_all(dir);
}
