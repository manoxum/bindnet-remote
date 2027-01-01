use super::*;

#[tokio::test(start_paused = true)]
#[cfg_attr(not(target_os = "linux"), ignore = "só o Linux cria o monitor extra")]
async fn an_extra_monitor_keeps_the_mouse_here() {
    let (mut a, mut b) = pair(("send", "receive")).await;
    assert_eq!(a.grabbed(), [Grab::Edges(vec![Side::Right].into())]);
    let view = |kind, data: &str| Event::Frame { node: ID.into(), kind, data: data.as_bytes().to_vec() };
    a.change(|node| node.screen = true);
    let _ = a.events.send(view(crate::wire::frames::VIEW, r#"{"width":1280,"height":720,"fps":30,"extend":true}"#));
    // Antes de o clique existir, só o acordo com ecrã no sentido certo o permitiria.
    settle().await;
    assert_eq!(a.grabbed(), []);
    let _ = a.events.send(Event::Ask(crate::ipc::Ask::Extend { node: ID.into() }));
    let _ = a.events.send(view(crate::wire::frames::VIEW, r#"{"width":1280,"height":720,"fps":30,"extend":true}"#));
    settle().await;
    assert_eq!(a.grabbed(), [Grab::Edges(vec![].into())]);
    let _ = a.events.send(view(crate::wire::frames::VIEW_STOP, ""));
    settle().await;
    assert_eq!(a.grabbed(), [Grab::Edges(vec![Side::Right].into())]);
    b.did();
}

#[tokio::test(start_paused = true)]
#[cfg_attr(not(target_os = "linux"), ignore = "só o Linux cria o monitor extra")]
async fn an_external_display_session_needs_no_click() {
    let (mut a, mut b) = pair(("send", "receive")).await;
    a.change(|node| node.display = "send".into());
    let data = br#"{"width":1280,"height":720,"fps":30,"extend":true}"#.to_vec();
    let _ = a.events.send(Event::Frame { node: ID.into(), kind: crate::wire::frames::VIEW, data });
    settle().await;
    assert_eq!(a.grabbed().last(), Some(&Grab::Edges(vec![].into())));
    // Acabada a sessão, o monitor vai-se e a borda volta.
    a.change(|node| node.display.clear());
    settle().await;
    assert_eq!(a.grabbed().last(), Some(&Grab::Edges(vec![Side::Right].into())));
    b.did();
}

/// Sem canal ou sem o nó o saber tocar, o som não vai; e nunca vai por duas vias.
#[tokio::test(start_paused = true)]
async fn sound_goes_once_and_only_to_who_can_play_it() {
    let (events, _waiting) = unbounded_channel();
    let node = Node { id: ID.into(), key: super::agreement::key(), display: "send".into(), ..Node::default() };
    let mut peer = Peer::new(node, std::path::Path::new("/nonexistent"), &events).unwrap();
    let mut sound = super::super::sound::Sound::default();
    sound.choose(crate::ipc::SoundGroup { enabled: true, nodes: vec![ID.into()], ..Default::default() });
    peer.greeting = Some(crate::wire::messages::Greeting { speaker: true, ..Default::default() });
    assert_eq!(sound.carries(ID, &peer), None);
    let link = crate::link::Link::new(Medium { kind: "network", name: "Cabo".into() }, "p".into(), "r".into(), true);
    assert!(peer.links.add(link));
    assert_eq!(sound.carries(ID, &peer), Some(crate::wire::frames::SPEAKER));
    // Sem estar escolhido no Bindnet continua a ser uma placa do sistema, mas não sem o acordo.
    sound.choose(crate::ipc::SoundGroup { enabled: true, ..Default::default() });
    assert_eq!(sound.carries(ID, &peer), Some(crate::wire::frames::SPEAKER));
    peer.node.display = "receive".into();
    assert_eq!(sound.carries(ID, &peer), None);
    peer.node.display = "send".into();
    peer.greeting = Some(Default::default());
    assert_eq!(sound.carries(ID, &peer), None);
    (peer.monitor, peer.hears) = (true, true);
    peer.showing = Some(super::super::peer::Task::spawn(std::future::pending()));
    assert_eq!(sound.carries(ID, &peer), Some(crate::wire::frames::AUDIO));
}

/// O celular ficaria na última imagem se só o monitor saísse daqui.
#[tokio::test(start_paused = true)]
async fn a_phone_is_told_that_its_monitor_ended() {
    let (events, _waiting) = unbounded_channel();
    let node = Node { id: ID.into(), key: super::agreement::key(), display: "send".into(), mobile: true, ..Node::default() };
    let mut peer = Peer::new(node.clone(), std::path::Path::new("/nonexistent"), &events).unwrap();
    let link = crate::link::Link::new(Medium { kind: "network", name: "Cabo".into() }, "p".into(), "r".into(), true);
    assert!(peer.links.add(link.clone()));
    peer.monitor = true;
    peer.update(Node { display: String::new(), mode: "send".into(), ..node });
    assert!(!peer.monitor);
    loop {
        let (kind, data) = link.queue.next().await;
        if kind == crate::wire::frames::VIEW_STOP {
            // Assim o celular não deixa de mostrar o ecrã dele a quem o esteja a ver.
            return assert_eq!(data, br#"{"extend":true}"#);
        }
    }
}

/// Tirar «ver o ecrã» a meio acaba a imagem que já corre, com a mesma chave e o rato na mesma.
#[tokio::test(start_paused = true)]
async fn a_narrower_agreement_stops_the_running_image() {
    let (events, _waiting) = unbounded_channel();
    let node = Node { id: ID.into(), key: super::agreement::key(), mode: "receive".into(), screen: true, ..Node::default() };
    let mut peer = Peer::new(node.clone(), std::path::Path::new("/nonexistent"), &events).unwrap();
    let running = || Some(super::super::peer::Task::spawn(std::future::pending()));
    peer.showing = running();
    peer.update(node.clone());
    assert!(peer.showing.is_some());
    peer.update(Node { screen: false, ..node.clone() });
    assert!(peer.showing.is_none() && peer.node.drives_me());
    // O monitor extra vale por outra sessão: não acaba com esta.
    peer.update(node.clone());
    (peer.showing, peer.monitor) = (running(), true);
    peer.update(Node { screen: false, ..node });
    assert!(peer.showing.is_some());
}

/// Um Windows não cria monitores: o pedido falha e o rato tem de voltar a passar a borda.
#[tokio::test(start_paused = true)]
async fn a_view_that_ends_by_itself_gives_the_edge_back() {
    let (mut a, mut b) = pair(("send", "receive")).await;
    a.grabbed();
    let events = a.events.clone();
    let _ = a.events.send(Event::Look(Box::new(move |hub| {
        let peer = hub.peers.get_mut(ID).unwrap();
        peer.monitor = true;
        peer.showing = Some(super::super::screens::follow(&events, ID, async {}));
        hub.arrange();
    })));
    settle().await;
    assert_eq!(a.grabbed().last(), Some(&Grab::Edges(vec![Side::Right].into())));
    b.did();
}

#[test]
fn a_tile_dragged_to_another_side_moves_the_monitor() {
    let before = Node { monitor_side: "right".into(), monitor_x: 1, ..Node::default() };
    let after = Node { monitor_side: "left".into(), monitor_x: -1, ..before.clone() };
    assert!(super::super::screens::moved(&before, &after));
    assert!(!super::super::screens::moved(&before, &Node { clipboard: true, ..before.clone() }));
}
