//! Um celular visto e controlado sem cabo, pelo app.
use super::*;
use crate::hub::peer::Peer;
use crate::link::{Link, Media, Rules};
use crate::phone::Phone;
use crate::wire::frames::{KEY, LEAVE};
use crate::wire::messages::Greeting;

fn phone(kind: &'static str, greeting: Greeting) -> (Peer, Arc<Link>) {
    let (events, _) = unbounded_channel();
    let node =
        Node { id: ID.into(), key: "07".repeat(32), mode: "send".into(), screen: true, mobile: true, enabled: true, side: "right".into(), ..Node::default() };
    let mut peer = Peer::new(node, "/nonexistent".as_ref(), &events).unwrap();
    let link = Link::new(Medium { kind, name: kind.into() }, kind.into(), kind.into(), true);
    assert!(peer.links.add(link.clone()));
    peer.links.respect(Rules::only(Media::theirs(&["network".into(), "usb".into(), "p2p".into()])));
    peer.greeting = Some(greeting);
    (peer, link)
}

fn shares() -> Greeting {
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
