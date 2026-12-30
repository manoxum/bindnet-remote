//! Três computadores: `a` mostra uma janela de `b` e arrasta o visor. O visor nunca é espelhado: o
//! espelho termina (para a origem) ou passa para `t`, decidido em `b`.
use super::super::agreement;
use super::*;
use crate::appwindow::protocol::VIEWER_MARK;
use crate::appwindow::system::Moved;
use crate::ipc::{Ask, Config, Node};
use crate::wire::frames::Side;

mod cases;

const TO_T: &str = "11112233-4455-6677-8899-aabbccddeeff";
const FROM_A: &str = "22222233-4455-6677-8899-aabbccddeeff";

struct Three {
    a: Computer,
    b: Computer,
    t: Computer,
    /// O que a janela de `a` recebe.
    shown: Receiver<Message>,
}

fn node(id: &str, name: &str, mode: &str, issuer: bool) -> Node {
    let side = if issuer && mode == "send" { "left" } else { "" };
    let (id, name, key, mode, side) = (id.into(), name.into(), agreement::key(), mode.into(), side.into());
    Node { id, name, key, mode, issuer, side, enabled: true, screen: true, ..Node::default() }
}

fn configure(computer: &Computer, nodes: Vec<Node>) {
    let config = Config {
        name: "x".into(),
        dir: "/nonexistent".into(),
        nodes,
        stun: String::new(),
        screens: Default::default(),
        sound: Default::default(),
        tunnels: vec![],
        max_guests: 0,
        restore_with_pin: false,
    };
    let _ = computer.events.send(Event::Ask(Ask::Config(config)));
}

/// `authorized`: o acordo entre `b` e `t` já deixa `t` controlar `b`; senão é `b` que controla `t`.
async fn three(authorized: bool) -> Three {
    let (mut a, mut b) = entered().await;
    let (in_b, in_t) = if authorized { ("receive", "send") } else { ("send", "receive") };
    let mut t = Computer::new(node(TO_T, "origem", in_t, false), 1000.0).await;
    let to_t = node(TO_T, "sala", in_b, true);
    let first = node(ID, "nó", "receive", false);
    configure(&b, vec![first.clone(), to_t.clone()]);
    let t_from_a = node(FROM_A, "quem vê", "receive", false);
    configure(&t, vec![t.node.clone(), t_from_a.clone()]);
    let a_to_t = node(FROM_A, "sala", "send", true);
    let mut a_to_b = node(ID, "nó", "send", true);
    a_to_b.side = "right".into();
    configure(&a, vec![a_to_b, a_to_t.clone()]);
    settle().await;
    b.node = to_t;
    connect(&b, &t).await;
    b.node = first;
    let in_t_node = std::mem::replace(&mut t.node, t_from_a);
    let in_a_node = std::mem::replace(&mut a.node, a_to_t);
    connect(&a, &t).await;
    (t.node, a.node) = (in_t_node, in_a_node);
    settle().await;
    drop_window(&b, Side::Left);
    settle().await;
    let mut shown = viewer(&a).await;
    infos(&mut shown);
    Three { a, b, t, shown }
}

/// O visor de `a` é largado na borda `side`: à direita está a origem, à esquerda `sala`.
async fn drag_viewer(three: &Three, side: Side) {
    let title = format!("{VIEWER_MARK}nó");
    let _ = three.a.events.send(Event::Window(Moved::Mirror { title, sides: vec![side], injected: false }));
    settle().await;
}

/// O visor que `t` abriu e o pedido de imagem dele.
async fn t_views(t: &Computer) {
    let (screen, _shown) = Screen::blank();
    let _ = t.events.send(Event::Viewer(Viewed::Opened { node: TO_T.into(), window: 9, screen }));
    from_t(t, VIEW, encode(&ViewRequest { width: 800, fps: 60, ..ViewRequest::default() }));
    settle().await;
}

fn from_t(t: &Computer, kind: u8, data: Vec<u8>) {
    let _ = t.events.send(Event::Viewer(Viewed::Frame { node: TO_T.into(), kind, data }));
}

async fn answer(b: &Computer, yes: bool) {
    let _ = b.events.send(Event::Consented { id: 1, yes });
    settle().await;
}

/// (`a` ainda vê, `t` já vê, `t` tem o empréstimo)
async fn who(b: &Computer) -> (bool, bool, bool) {
    look(b, |hub| (hub.peers[ID].showing.is_some(), hub.peers[TO_T].showing.is_some(), hub.peers[TO_T].lent)).await
}
