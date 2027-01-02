//! A ordem por que o rato anda: portátil (0) | vizinho (1) | HDMI a projetar o nó projetado (2).
use super::*;
use crate::ipc::{Cells, Spot};

/// `a` é o portátil, `b` o nó projetado (com uma célula antiga, entre o vizinho e o HDMI) e `far` o vizinho.
pub(super) async fn row() -> (Computer, Computer, Computer) {
    let (a, b) = pair(("send", "receive")).await;
    let neighbour = Computer::new(
        Node { id: BESIDE.into(), key: super::super::agreement::key(), mode: "receive".into(), clipboard_files: true, ..Node::default() },
        1000.0,
    )
    .await;
    let shown = Node { screen: true, clipboard_files: true, x: 2, ..a.node.clone() };
    let near = Node {
        id: BESIDE.into(),
        key: super::super::agreement::key(),
        mode: "send".into(),
        enabled: true,
        issuer: true,
        clipboard_files: true,
        x: 1,
        ..Node::default()
    };
    let screens: Cells = [("eDP-1".to_string(), Spot { x: 0, y: 0 }), ("HDMI-1".to_string(), Spot { x: 3, y: 0 })].into_iter().collect();
    let config = Config {
        name: "a".into(),
        dir: "/nonexistent".into(),
        nodes: vec![shown, near],
        screens,
        stun: String::new(),
        sound: Default::default(),
        tunnels: vec![],
        max_guests: 0,
        listed: false,
    };
    let _ = a.events.send(Event::Ask(Ask::Config(config)));
    link_as(&a, &neighbour, "q").await;
    monitors(&a, &["eDP-1", "HDMI-1"]);
    settle().await;
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.project_monitor(ID, "HDMI-1"))));
    settle().await;
    (a, b, neighbour)
}

#[tokio::test(start_paused = true)]
async fn the_mouse_follows_the_grid_through_a_projected_monitor() {
    let (mut a, mut shown, mut neighbour) = row().await;
    // Só na horizontal, e só o vizinho: nada por cima nem por baixo, e o nó projetado não conta duas vezes.
    let homex_beside = |side| (side, BESIDE.to_string());
    assert_eq!(neighbours(&a).await, [homex_beside(Side::Left), homex_beside(Side::Right)]);
    let doors = look(&a, |hub| hub.pilot.beside(&hub.peers)).await;
    assert_eq!(doors.iter().map(|door| (door.side, door.on.x)).collect::<Vec<_>>(), [(Side::Left, 1920.0), (Side::Right, 0.0)]);
    let edges = a.grabbed().into_iter().rev().find_map(|grab| if let Grab::Edges(edges) = grab { Some(edges) } else { None }).unwrap();
    assert_eq!(edges.sides, [Side::Left, Side::Right]);
    assert_eq!(edges.through.iter().map(|(area, side)| (area.x, *side)).collect::<Vec<_>>(), [(1920.0, Side::Left), (0.0, Side::Right)]);
    (neighbour.did(), shown.did());

    // Do portátil para a direita: primeiro o vizinho, depois o HDMI.
    a.input(Input::Activated { side: Side::Right, x: 1919.0, y: 500.0 });
    settle().await;
    assert!(matches!(neighbour.did()[..], [Act::Enter(Side::Left, _)]));
    a.input(Input::Motion(2000.0, 0.0));
    settle().await;
    assert!(matches!(a.grabbed()[..], [Grab::Release(Some((x, _)))] if (1920.0..1940.0).contains(&x)), "chega ao HDMI pela esquerda");

    // E de volta, pelo mesmo caminho.
    a.input(Input::Activated { side: Side::Left, x: 1920.0, y: 500.0 });
    a.input(Input::Motion(-2000.0, 0.0));
    settle().await;
    assert!(neighbour.did().iter().any(|act| matches!(act, Act::Enter(Side::Right, _))));
    assert!(matches!(a.grabbed()[..], [Grab::Release(Some((x, _)))] if (1900.0..1920.0).contains(&x)), "chega ao portátil pela direita");
    assert_eq!(shown.did(), [], "o nó projetado só se alcança pelo monitor que o mostra");
}

#[tokio::test(start_paused = true)]
async fn without_the_node_between_the_mouse_still_reaches_the_other_monitor() {
    let (mut a, _financas, mut neighbour) = row().await;
    let _ = a.events.send(Event::Look(Box::new(|hub| {
        hub.peers.get_mut(BESIDE).unwrap().node.enabled = false;
        // Como o sistema os deixa com um nó no meio: desviados, a tocar num píxel.
        hub.pilot.home[1].1 = Area { x: 1919.0, y: 1080.0, width: 1920.0, height: 1080.0 };
    })));
    settle().await;
    a.grabbed();
    a.input(Input::Activated { side: Side::Right, x: 1919.0, y: 540.0 });
    settle().await;
    assert!(matches!(a.grabbed()[..], [Grab::Release(Some((x, y)))] if (1919.0..1930.0).contains(&x) && y > 1080.0));
    assert!(neighbour.did().iter().all(|act| !matches!(act, Act::Enter(..))));
}

#[tokio::test(start_paused = true)]
async fn whoever_enters_here_cannot_reach_the_node_shown_on_a_monitor() {
    let (a, _financas, _homex) = row().await;
    let allowed = |screen: Option<Option<u8>>| {
        look(&a, move |hub| crate::hub::screens::fence::allowed(&hub.monitors, &hub.projected, screen).iter().map(|area| area.x).collect::<Vec<_>>())
    };
    assert_eq!(allowed(Some(None)).await, [0.0], "o HDMI mostra o nó projetado: fica de fora");
    assert_eq!(allowed(Some(Some(1))).await, [1920.0], "pôs esse monitor na grelha dele");
    assert_eq!(allowed(Some(Some(200))).await, [0.0], "um monitor que não há não abre tudo");
    assert!(allowed(None).await.is_empty(), "sem ter entrado não há mapa: anda por todos");
}

#[tokio::test(start_paused = true)]
async fn what_is_dropped_on_a_monitor_goes_to_the_neighbour_of_that_monitor() {
    let (a, _financas, _homex) = row().await;
    // Um nó à esquerda do portátil: a borda esquerda de cada monitor dá para um computador diferente.
    let first = |at: (f64, f64)| {
        look(&a, move |hub| {
            hub.pilot.pointed(at);
            hub.pilot.beside(&hub.peers).into_iter().find(|beside| beside.side == Side::Left).map(|beside| beside.on.x)
        })
    };
    assert_eq!(first((2000.0, 500.0)).await, Some(1920.0));
    assert_eq!(first((10.0, 500.0)).await, Some(1920.0), "o portátil não tem ninguém à esquerda");
}

#[tokio::test(start_paused = true)]
async fn a_node_behind_its_secure_screen_is_passed_over() {
    let (mut a, _financas, mut neighbour) = row().await;
    let _ = a.events.send(Event::Look(Box::new(|hub| {
        hub.peers.get_mut(BESIDE).unwrap().walled = Some(tokio::time::Instant::now());
        hub.pilot.home[1].1 = Area { x: 1919.0, y: 1080.0, width: 1920.0, height: 1080.0 };
    })));
    settle().await;
    (a.grabbed(), neighbour.did());
    a.input(Input::Activated { side: Side::Right, x: 1919.0, y: 540.0 });
    settle().await;
    assert!(matches!(a.grabbed()[..], [Grab::Release(Some((_, y)))] if y > 1080.0), "segue para o HDMI");
    assert!(neighbour.did().iter().all(|act| !matches!(act, Act::Enter(..))));
    // No Windows ficam encostados e a passagem também se capta: chega-se na mesma ao outro lado.
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.pilot.home[1].1 = Area { x: 1920.0, y: 0.0, width: 1920.0, height: 1080.0 })));
    a.input(Input::Activated { side: Side::Right, x: 1919.0, y: 540.0 });
    settle().await;
    assert!(matches!(a.grabbed()[..], [Grab::Release(Some((x, _)))] if (1920.0..1940.0).contains(&x)));
}
