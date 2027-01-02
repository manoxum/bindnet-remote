//! A cadeia: `a` usa `b`, e `b` tem aberta a janela do ecrã de `c`.
use super::*;
use crate::hub::Hub;
use crate::screen::viewer;
use crate::wire::conn::{self, NETWORK};
use crate::wire::frames::{CLIPBOARD, CLIPBOARD_REQUEST};

mod carried;
mod late;
mod stale;

const FAR: &str = "ffeeddcc-bbaa-9988-7766-554433221100";

/// `b` controla `c`, que se cala (área de transferência desligada lá): as respostas são as do teste.
async fn chain(dir: &Path) -> (Computer, Computer, Computer) {
    let (a, mut b) = ready(dir, ("send", "receive")).await;
    let node = |mode: &str, issuer, clipboard| Node {
        id: FAR.into(),
        key: crate::hub::tests::agreement::key(),
        name: "c".into(),
        mode: mode.into(),
        issuer,
        clipboard,
        clipboard_files: clipboard,
        ..Node::default()
    };
    let c = Computer::new(node("receive", false, false), 1000.0).await;
    let store = dir.join("c");
    look(&c, move |hub| {
        hub.peers[FAR].clip.inbound.move_to(&store);
        hub.dir = store;
    });
    let config = Config {
        name: "b".into(),
        dir: "/nonexistent".into(),
        nodes: vec![b.node.clone(), node("send", true, true)],
        stun: String::new(),
        screens: Default::default(),
        sound: Default::default(),
        tunnels: vec![],
        max_guests: 0,
        listed: false,
    };
    let _ = b.events.send(Event::Ask(crate::ipc::Ask::Config(config)));
    link(&b, &c).await;
    let (screen, shown) = viewer::Screen::blank();
    std::mem::forget(shown);
    let _ = b.events.send(Event::Viewer(viewer::Event::Opened { node: FAR.into(), window: 1, screen }));
    window(&b, CLIPBOARD);
    settle().await;
    b.did();
    (a, b, c)
}

async fn link(b: &Computer, c: &Computer) {
    let (near, far) = duplex(64 << 10);
    let mine = Node { issuer: true, ..c.node.clone() }.secret().unwrap();
    let theirs = c.node.secret().unwrap();
    let (dialed, accepted) = tokio::join!(conn::dial(Box::new(near), NETWORK, &mine), conn::accept(Box::new(far), |_| Some(theirs.clone())));
    let ((ar, aw), (br, bw, ..)) = (dialed.unwrap(), accepted.unwrap());
    let connected = |reader, writer, dialed| {
        let medium = Medium { kind: "network", name: "Cabo".into() };
        Event::Connected(Box::new(Connected { node: mine.id, reader, writer, medium, path: "q".into(), remote: "r".into(), dialed, ends: None, flows: None }))
    };
    let _ = (b.events.send(connected(ar, aw, true)), c.events.send(connected(br, bw, false)));
    settle().await;
}

fn window(b: &Computer, kind: u8) {
    let _ = b.events.send(Event::Viewer(viewer::Event::Frame { node: FAR.into(), kind, data: vec![] }));
}

fn look(computer: &Computer, then: impl FnOnce(&mut Hub) + Send + 'static) {
    let _ = computer.events.send(Event::Look(Box::new(then)));
}

/// O último texto que `b` trocou com o nó.
async fn text_to(b: &Computer, id: &'static str) -> String {
    let (tell, told) = tokio::sync::oneshot::channel();
    look(b, move |hub| drop(tell.send(hub.peers[id].clip.text.clone())));
    told.await.unwrap()
}

/// `a` sai de `b` e pede o que lá está copiado.
async fn leave(b: &Computer) {
    look(b, |hub| hub.frame(ID, CLIPBOARD_REQUEST, vec![]));
    settle().await;
}

#[tokio::test]
async fn what_was_copied_on_c_reaches_a_when_the_pointer_leaves_b() {
    let tree = Tree::new("cadeia");
    let (_a, b, _c) = chain(&tree.0).await;
    COPIED.set("de b".into());
    leave(&b).await;
    assert_eq!(text_to(&b, ID).await, "", "espera pela resposta de c");
    look(&b, |hub| hub.frame(FAR, CLIPBOARD, b"de c".to_vec()));
    settle().await;
    assert_eq!(text_to(&b, ID).await, "de c");
}

#[tokio::test]
async fn a_silent_c_does_not_leave_a_without_an_answer() {
    let tree = Tree::new("cadeia-muda");
    let (_a, b, _c) = chain(&tree.0).await;
    COPIED.set("de b".into());
    leave(&b).await;
    sleep(Duration::from_millis(800)).await;
    assert_eq!(text_to(&b, ID).await, "de b");
}

#[tokio::test]
async fn what_a_brings_goes_on_to_c_only_while_its_window_has_the_focus() {
    let tree = Tree::new("cadeia-ida");
    let (_a, b, _c) = chain(&tree.0).await;
    look(&b, |hub| hub.frame(ID, CLIPBOARD, b"de a".to_vec()));
    settle().await;
    assert_eq!(text_to(&b, FAR).await, "de a");
    window(&b, CLIPBOARD_REQUEST);
    settle().await;
    look(&b, |hub| hub.frame(ID, CLIPBOARD, b"outro".to_vec()));
    settle().await;
    assert_eq!(text_to(&b, FAR).await, "de a");
}
