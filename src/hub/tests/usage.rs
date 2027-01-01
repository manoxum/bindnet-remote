//! O que o agente conta para o histórico.
use super::*;
use crate::hub::{peer::Peer, usage};
use crate::ipc::SessionUse;
use crate::wire::frames::{KEY, VIEW};

fn peer(mode: &str) -> Peer {
    let (events, _) = unbounded_channel();
    let node = Node { id: ID.into(), key: super::agreement::key(), mode: mode.into(), screen: true, ..Node::default() };
    Peer::new(node, "/nonexistent".as_ref(), &events).unwrap()
}

fn seen(kind: &'static str, direction: &'static str, uses: &[&'static str]) -> SessionUse {
    SessionUse { kind, direction, uses: uses.to_vec(), medium: "" }
}

#[tokio::test(start_paused = true)]
async fn idle_agreements_are_not_sessions_and_gestures_are() {
    let mut peer = peer("both");
    assert_eq!(usage::sessions(&peer, false), []);
    assert_eq!(usage::sessions(&peer, true), [seen("control", "out", &["control"])]);
    peer.last_gesture = Some(Instant::now());
    assert_eq!(usage::sessions(&peer, false), [seen("control", "in", &["control"])]);
    sleep(Duration::from_secs(4)).await;
    assert_eq!(usage::sessions(&peer, false), []);
}

#[tokio::test(start_paused = true)]
async fn a_view_without_a_link_is_over() {
    let mut peer = peer("both");
    peer.showing = Some(crate::hub::peer::Task::spawn(std::future::pending()));
    peer.usage.window(VIEW, br#"{"width":1280,"fps":30,"audio":true}"#);
    peer.usage.window(KEY, &[0, 30, 1]);
    assert_eq!(usage::sessions(&peer, false), [], "a imagem guardada sem ligação não conta");
}

#[tokio::test(start_paused = true)]
async fn sound_is_heard_while_it_arrives() {
    let mut peer = peer("both");
    assert!(!peer.usage.hearing());
    assert!(peer.usage.hear() && !peer.usage.hear(), "só o primeiro é novidade");
    assert!(peer.usage.hearing());
    sleep(Duration::from_secs(4)).await;
    assert!(!peer.usage.hearing() && peer.usage.hear());
}

/// Som que o acordo não deixa tocar aqui não conta: outro nó não abranda nada só por o enviar.
#[tokio::test(start_paused = true)]
async fn refused_sound_is_not_heard() {
    let (a, _b) = pair(("send", "receive")).await;
    let _ = a.events.send(Event::Frame { node: ID.into(), kind: crate::wire::frames::SPEAKER, data: vec![0; 64] });
    settle().await;
    let (send, receive) = tokio::sync::oneshot::channel();
    let look = move |hub: &mut Hub| {
        hub.tell(true);
        let _ = send.send(hub.told.nodes[ID].hearing);
    };
    let _ = a.events.send(Event::Look(Box::new(look)));
    assert!(!receive.await.unwrap());
}

async fn told(computer: &Computer, change: impl FnOnce(&mut Peer) + Send + 'static) -> Vec<SessionUse> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let look = move |hub: &mut Hub| {
        change(hub.peers.get_mut(ID).unwrap());
        hub.tell(true);
        let _ = send.send(hub.told.nodes[ID].sessions.clone());
    };
    let _ = computer.events.send(Event::Look(Box::new(look)));
    receive.await.unwrap()
}

/// De ponta a ponta entre dois computadores: cada um conta o seu sentido e por que canal.
#[tokio::test(start_paused = true)]
async fn both_sides_tell_their_own_direction() {
    let (a, b) = pair(("send", "receive")).await;
    assert_eq!(told(&a, |_| ()).await, [], "estar ligado não é uma sessão");
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Motion(300.0, 10.0));
    settle().await;
    let expected = |kind, direction, uses: &[&'static str]| [SessionUse { medium: "network", ..seen(kind, direction, uses) }];
    assert_eq!(told(&a, |_| ()).await, expected("control", "out", &["control"]));
    assert_eq!(told(&b, |_| ()).await, expected("control", "in", &["control"]));

    // Com a imagem e o som; depois, só um monitor extra.
    let watch = |monitor: bool| {
        move |peer: &mut Peer| {
            peer.showing = Some(crate::hub::peer::Task::spawn(std::future::pending()));
            (peer.monitor, peer.usage.heard) = (monitor, !monitor);
        }
    };
    assert_eq!(told(&b, watch(false)).await, expected("control", "in", &["control", "image", "sound"]));
    a.input(Input::Motion(-400.0, 0.0));
    settle().await;
    assert_eq!(told(&a, |_| ()).await, []);
    assert_eq!(told(&b, watch(true)).await, expected("display", "out", &["image"]));

    // Acabado o acordo não fica nada em uso.
    assert_eq!(told(&b, |peer| peer.links.close()).await, []);
}

/// O custo para quem controla: `cargo test -- --ignored cost_of_telling --nocapture`.
#[tokio::test]
#[ignore]
async fn cost_of_telling() {
    let mut peer = peer("both");
    let turns = 1_000_000;
    let started = std::time::Instant::now();
    for turn in 0..turns {
        std::hint::black_box(&mut peer).usage.window(KEY, std::hint::black_box(&[0, turn as u8, 1]));
    }
    let gesture = started.elapsed() / turns;
    let started = std::time::Instant::now();
    for _ in 0..turns / 10 {
        std::hint::black_box(usage::sessions(std::hint::black_box(&peer), true));
    }
    eprintln!("por gesto na janela: {gesture:?}; por estado contado: {:?}", started.elapsed() / (turns / 10));
}

/// As pastas partilhadas esperam por este aviso para se afastarem do controle.
#[tokio::test(start_paused = true)]
async fn a_session_is_told_the_moment_it_starts_and_ends() {
    let (_a, b) = pair(("send", "receive")).await;
    let told = async |events: &UnboundedSender<Event>| {
        let (send, receive) = tokio::sync::oneshot::channel();
        let look = move |hub: &mut Hub| drop(send.send((hub.told.nodes[ID].controlled, hub.told_at)));
        events.send(Event::Look(Box::new(look))).ok().unwrap();
        receive.await.unwrap()
    };
    let gesture = |kind, data| b.events.send(Event::Frame { node: ID.into(), kind, data }).ok().unwrap();
    assert!(!told(&b.events).await.0);
    gesture(KEY, vec![0, 30, 1]);
    let (controlled, at) = told(&b.events).await;
    assert!(controlled);
    gesture(KEY, vec![0, 30, 0]);
    assert_eq!(told(&b.events).await.1, at, "a meio não se repete");
    gesture(crate::wire::frames::LEAVE, vec![]);
    assert!(!told(&b.events).await.0);
}

/// A janela sabe por onde vem a imagem, e só ouve falar disso quando muda.
#[tokio::test(start_paused = true)]
async fn the_window_hears_how_the_image_arrives_once() {
    use crate::screen::viewer::Screen;
    let (a, _b) = pair(("send", "receive")).await;
    let (send, receive) = tokio::sync::oneshot::channel();
    let look = move |hub: &mut Hub| {
        let peer = hub.peers.get_mut(ID).unwrap();
        let (screen, mut shown) = Screen::blank();
        peer.window = Some((1, screen));
        peer.tell_path();
        let first = shown.try_recv().unwrap().into_data();
        peer.tell_path();
        let again = shown.try_recv().is_ok();
        let (screen, mut shown) = Screen::blank();
        peer.window = Some((2, screen));
        peer.tell_path();
        let _ = send.send((first, again, shown.try_recv().is_ok()));
    };
    let _ = a.events.send(Event::Look(Box::new(look)));
    let (first, again, reopened) = receive.await.unwrap();
    assert_eq!(first[0], crate::wire::frames::PATH);
    let told: serde_json::Value = serde_json::from_slice(&first[1..]).unwrap();
    assert!(told["by"].is_string(), "{told}");
    assert!(!again, "repetido sem mudar nada");
    assert!(reopened, "uma janela nova ainda não sabe");
}
