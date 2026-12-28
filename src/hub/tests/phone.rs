//! Um celular visto e controlado sem cabo, pelo app.
use super::*;
use crate::hub::peer::Peer;
use crate::link::{Link, Media, Rules};
use crate::phone::Phone;
use crate::screen::viewer;
use crate::wire::frames::{BLIND, KEY, LEAVE, LOCKED, MAY_CONTROL, VIDEO, VIEW, VIEW_STOP};
use crate::wire::messages::Greeting;

pub(super) fn phone(kind: &'static str, greeting: Greeting) -> (Peer, Arc<Link>) {
    let (events, _) = unbounded_channel();
    let node = Node {
        id: ID.into(),
        key: super::agreement::key(),
        mode: "send".into(),
        screen: true,
        mobile: true,
        enabled: true,
        side: "right".into(),
        ..Node::default()
    };
    let mut peer = Peer::new(node, "/nonexistent".as_ref(), &events).unwrap();
    let link = Link::new(Medium { kind, name: kind.into() }, kind.into(), kind.into(), true);
    assert!(peer.links.add(link.clone()));
    peer.links.respect(Rules::only(Media::theirs(&["network".into(), "usb".into(), "p2p".into()])));
    peer.greeting = Some(greeting);
    (peer, link)
}

pub(super) fn shares() -> Greeting {
    Greeting { width: 1080, height: 2400, accepts: true, shares_screen: true, ..Greeting::default() }
}

#[tokio::test(start_paused = true)]
async fn a_phone_is_reached_by_any_accepted_medium() {
    for kind in ["network", "p2p", "usb"] {
        let (mut peer, link) = phone(kind, shares());
        assert_eq!((peer.reachable(), peer.visible()), (Some((1080.0, 2400.0)), true), "{kind}");
        peer.drive(KEY, vec![0, 30, 1]);
        while link.queued().await != KEY {}
    }
    // Só deixa ver: a janela abre, o rato não vai para lá.
    let (peer, _link) = phone("network", Greeting { accepts: false, ..shares() });
    assert_eq!((peer.reachable(), peer.visible()), (None, true));
    // Sem acordo para o controlar, o que ele anuncia não conta.
    let (mut peer, _link) = phone("network", shares());
    peer.node.mode = "receive".into();
    assert_eq!((peer.reachable(), peer.visible()), (None, false));
    let (peer, _link) = phone("network", Greeting { width: 1080, height: 2400, ..Greeting::default() });
    assert_eq!((peer.reachable(), peer.visible()), (None, false), "app antigo");
}

#[tokio::test(start_paused = true)]
async fn the_cable_comes_first_and_losing_it_falls_back_to_the_app() {
    let (mut peer, link) = phone("network", shares());
    let (acts, mut did) = unbounded_channel();
    peer.phone = Some(Phone::fake("x", acts));
    // O aparelho ainda não respondeu: continua pelo app.
    assert_eq!((peer.by_adb(), peer.reachable()), (None, Some((1080.0, 2400.0))));
    peer.phone_screen = Some((720, 1600));
    assert_eq!(peer.reachable(), Some((720.0, 1600.0)));
    peer.drive(KEY, vec![0, 30, 1]);
    assert_eq!(did.try_recv().ok(), Some(Act::Key(30, true)));
    peer.phone_screen = None;
    peer.drive(LEAVE, vec![]);
    while link.queued().await != LEAVE {}
    assert!(did.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn out_of_sight_is_what_the_phone_says() {
    let sight = |watching, width| phone("network", Greeting { watching, width, ..shares() }).0.out_of_sight();
    assert_eq!((sight(None, 0), sight(None, 1080)), (true, false), "a regra antiga");
    assert_eq!((sight(Some(false), 1080), sight(Some(true), 0)), (true, false));
}

/// O app gravava o ecrã para ninguém e deixava o codificador do celular ocupado.
#[tokio::test]
async fn the_app_stops_recording_when_the_cable_shows_the_screen() {
    let (events, _waiting) = unbounded_channel();
    let viewer = Viewer::start(events::forward(&events, Event::Viewer), |_| Ok(())).await.unwrap();
    let config = Config {
        name: "x".into(),
        dir: "/nonexistent".into(),
        nodes: vec![],
        stun: String::new(),
        screens: Default::default(),
        sound: Default::default(),
        tunnels: vec![],
        max_guests: 0,
        restore_with_pin: false,
    };
    let system = System {
        host: Arc::new(Host::new("/nonexistent".into())),
        acts: unbounded_channel().0,
        grab: unbounded_channel().0,
        wanted: watch::channel(None).0,
        shared: watch::channel(Default::default()).0,
    };
    let mut hub = Hub::assemble(&config, events, system, viewer);
    let (peer, link) = phone("network", shares());
    hub.peers.insert(ID.into(), peer);
    let (screen, mut shown) = viewer::Screen::blank();
    hub.window(viewer::Event::Opened { node: ID.into(), window: 1, screen });
    assert_eq!(shown.try_recv().unwrap().into_data()[..], [MAY_CONTROL], "o telefone aceita ser controlado");
    assert_eq!(shown.try_recv().unwrap().into_data()[..], [BLIND, 0], "o app desenha o ponteiro na imagem");
    assert_eq!(shown.try_recv().unwrap().into_data()[..], [LOCKED, 0], "não falta PIN nenhum");
    let view = br#"{"width":1920,"height":1080,"fps":60,"audio":false}"#.to_vec();
    hub.window(viewer::Event::Frame { node: ID.into(), kind: VIEW, data: view });
    until(&link, VIEW, "o pedido").await;
    hub.frame(ID, VIDEO, vec![0; 9]);
    assert!(shown.try_recv().is_ok(), "sem cabo, a imagem é a do app");
    let peer = hub.peers.get_mut(ID).unwrap();
    (peer.phone, peer.phone_screen) = (Some(Phone::fake("nenhum", unbounded_channel().0)), Some((1080, 2400)));
    hub.view_again(ID);
    until(&link, VIEW_STOP, "a imagem passou para o cabo").await;
    hub.frame(ID, VIDEO, vec![0; 9]);
    assert!(shown.try_recv().is_err(), "as duas imagens misturavam-se");
    hub.window(viewer::Event::Closed { node: ID.into(), window: 1 });
    until(&link, VIEW_STOP, "a janela fechou-se").await;
}

#[tokio::test(start_paused = true)]
async fn the_window_knows_whether_the_phone_can_be_controlled() {
    let told = |greeting: Greeting| {
        let (mut peer, _link) = phone("network", greeting);
        let (screen, mut shown) = viewer::Screen::blank();
        peer.window = Some((1, screen));
        peer.tell_window();
        let said = shown.try_recv().unwrap().into_data();
        assert_eq!(said[0], MAY_CONTROL);
        String::from_utf8(said[1..].to_vec()).unwrap()
    };
    assert_eq!(told(shares()), "");
    let why = told(Greeting { accepts: false, lacks: "accessibility".into(), ..shares() });
    assert!(why.contains("Acessibilidade"), "{why}");
}

async fn until(link: &Link, kind: u8, what: &str) {
    let sent = async { while link.queued().await != kind {} };
    tokio::time::timeout(Duration::from_secs(1), sent).await.expect(what);
}
