//! Um monitor a projetar outro nó («Projetar neste monitor») conta como esse nó vizinho em
//! qualquer borda sua: é o que o utilizador está a ver, mesmo que a grelha de KVM normal diga
//! outra coisa (ou nada) para esse monitor.
use tokio::io::duplex;

use super::*;
use crate::ipc::Ask;
use crate::wire::messages::Monitor;

mod exits;
mod window;

/// O nó que se vai projetar num monitor; o nó real, mais além na grelha, que a projeção ofusca.
const BESIDE: &str = "ffeeddcc-bbaa-9988-7766-554433221100";

async fn look<T: Send + 'static>(on: &Computer, read: impl FnOnce(&mut Hub) -> T + Send + 'static) -> T {
    let (tell, told) = tokio::sync::oneshot::channel();
    let _ = on.events.send(Event::Look(Box::new(move |hub| drop(tell.send(read(hub))))));
    told.await.unwrap()
}

/// Liga `a` a outro computador, como `tests::connect`, mas por um caminho (`path`) próprio: para
/// ter mais do que um nó ligado ao mesmo `a` ao mesmo tempo.
async fn link_as(a: &Computer, b: &Computer, path: &'static str) {
    let (near, far) = duplex(64 << 10);
    let mine = Node { id: b.node.id.clone(), issuer: true, ..b.node.clone() }.secret().unwrap();
    let theirs = b.node.secret().unwrap();
    let (dialed, accepted) = tokio::join!(conn::dial(Box::new(near), NETWORK, &mine), conn::accept(Box::new(far), |_| Some(theirs.clone())));
    let ((ar, aw), (br, bw, ..)) = (dialed.unwrap(), accepted.unwrap());
    let connected = |reader, writer, dialed| {
        let medium = Medium { kind: "network", name: "Cabo".into() };
        Event::Connected(Box::new(Connected { node: mine.id, reader, writer, medium, path: path.into(), remote: "r".into(), dialed, ends: None, flows: None }))
    };
    let _ = (a.events.send(connected(ar, aw, true)), b.events.send(connected(br, bw, false)));
    settle().await;
}

fn monitors(a: &Computer, names: &[&str]) {
    let monitor =
        |at: usize, name: &str| Monitor { name: name.into(), x: (at as i32) * 1920, width: 1920, height: 1080, primary: at == 0, ..Monitor::default() };
    let list = names.iter().enumerate().map(|(at, name)| monitor(at, name)).collect();
    let _ = a.events.send(Event::Monitors(list));
}

/// (lado, nó) de todos os vizinhos: por ordem, para a comparação não depender do `BTreeMap`.
async fn neighbours(a: &Computer) -> Vec<(Side, String)> {
    look(a, |hub| {
        let mut found = hub.pilot.neighbours(&hub.peers);
        found.sort_by_key(|(side, node)| (side.name().to_string(), node.clone()));
        found
    })
    .await
}

#[tokio::test(start_paused = true)]
async fn a_projected_monitor_outranks_a_real_neighbour_of_the_kvm_grid() {
    // este: dois monitores (DP-1 em (0,0), HDMI-1 em (1,0)); BESIDE fica mais além, em (2,0) -
    // sem a projeção, é ele o vizinho real à direita do HDMI-1.
    let (a, mut b) = pair(("send", "receive")).await;
    let far = Computer::new(Node { id: BESIDE.into(), key: super::agreement::key(), mode: "receive".into(), ..Node::default() }, 1000.0).await;
    let config = Config {
        name: "a".into(),
        dir: "/nonexistent".into(),
        nodes: vec![
            Node { screen: true, ..a.node.clone() },
            Node { id: BESIDE.into(), key: super::agreement::key(), mode: "send".into(), enabled: true, issuer: true, x: 2, ..Node::default() },
        ],
        screens: Default::default(),
        stun: String::new(),
        sound: Default::default(),
        tunnels: vec![],
        max_guests: 0,
    };
    let _ = a.events.send(Event::Ask(Ask::Config(config)));
    link_as(&a, &far, "q").await;
    monitors(&a, &["DP-1", "HDMI-1"]);
    settle().await;

    // Sem projeção: a borda direita do HDMI-1 (célula (1,0)) já leva ao nó real mais além.
    let before = neighbours(&a).await;
    assert!(before.contains(&(Side::Right, BESIDE.into())), "{before:?}");

    // «Projetar neste monitor»: o HDMI-1 passa a mostrar `b` (ID); a sua borda direita passa a
    // ser dele, mesmo havendo um nó real mais além na mesma direção.
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.project_monitor(ID, "HDMI-1"))));
    settle().await;
    let after = neighbours(&a).await;
    assert!(after.contains(&(Side::Right, ID.into())), "{after:?}");
    assert!(!after.iter().any(|(_, node)| node == BESIDE), "a projeção devia ganhar ao vizinho real: {after:?}");

    b.did();
}

#[tokio::test(start_paused = true)]
async fn a_projected_monitor_opens_a_gate_with_no_kvm_neighbour_at_all() {
    // Um só computador, dois monitores, sem nenhum nó na grelha: sem projeção não há vizinho
    // nenhum; com projeção, o monitor projetado ganha-o em todos os lados.
    let (mut a, _shown) = pair(("send", "receive")).await;
    // Sem posição na grelha de KVM: só «Projetar neste monitor» é que o vai pôr nalgum lado.
    a.change(|node| {
        node.screen = true;
        node.side.clear();
    });
    monitors(&a, &["DP-1", "HDMI-1"]);
    settle().await;

    assert!(neighbours(&a).await.is_empty(), "sem projeção não há vizinho do segundo monitor");

    let _ = a.events.send(Event::Look(Box::new(|hub| hub.project_monitor(ID, "HDMI-1"))));
    settle().await;
    let after = neighbours(&a).await;
    for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
        assert!(after.contains(&(side, ID.into())), "{side:?} devia levar ao nó projetado: {after:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn without_projection_the_grid_behaves_as_before() {
    // Um só monitor, um nó à direita: comportamento de sempre, sem nenhum `projected`.
    let (a, mut b) = pair(("send", "receive")).await;
    assert_eq!(neighbours(&a).await, vec![(Side::Right, ID.into())]);
    b.did();
}
