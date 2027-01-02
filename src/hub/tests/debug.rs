//! A depuração de um celular: só a quem a anuncia, e ligar só de perto.
use super::phone::{phone, shares};
use super::*;
use crate::hub::debug::{DebugAsk, answer, fresh, is_near, request, status, tunnel};
use crate::link::Link;
use crate::wire::frames::DEBUG_SET;
use crate::wire::messages::Greeting;

fn asks(at: u64, on: bool, kind: &'static str, adb: &str) -> (crate::hub::peer::Peer, Arc<Link>) {
    let (mut peer, link) = phone(kind, Greeting { adb: adb.into(), ..shares() });
    peer.node.debug_ask = Some(DebugAsk { at, on });
    (peer, link)
}

fn state(peer: &crate::hub::peer::Peer) -> &'static str {
    status(peer).unwrap().state
}

#[tokio::test(start_paused = true)]
async fn turning_on_goes_by_the_cable_and_only_its_answer_counts() {
    let (mut peer, link) = asks(7, true, "usb", "off");
    assert!(request(&mut peer));
    while link.queued().await != DEBUG_SET {}
    assert_eq!(state(&peer), "asking");
    assert!(!answer(&mut peer, br#"{"id":6,"result":"done"}"#));
    assert!(!answer(&mut peer, br#"{"id":7,"result":"qualquer"}"#));
    assert!(answer(&mut peer, br#"{"id":7,"result":"refused"}"#));
    assert_eq!(state(&peer), "refused");
    peer.greeting.as_mut().unwrap().adb = "on".into();
    assert_eq!(state(&peer), "");
}

#[tokio::test(start_paused = true)]
async fn turning_on_never_goes_by_the_internet_but_off_always_does() {
    let (mut peer, _link) = asks(1, true, "p2p", "off");
    assert!(request(&mut peer));
    assert_eq!(state(&peer), "unavailable");
    let (mut peer, link) = asks(2, false, "p2p", "on");
    assert!(request(&mut peer));
    while link.queued().await != DEBUG_SET {}
}

#[tokio::test(start_paused = true)]
async fn a_phone_that_does_not_offer_it_is_not_asked() {
    let (mut peer, _link) = asks(1, true, "usb", "");
    assert!(!request(&mut peer) && status(&peer).is_none());
    let (mut peer, _link) = asks(1, true, "usb", "off");
    peer.node.mode = "receive".into();
    assert!(!request(&mut peer));
}

#[test]
fn only_a_newer_request_acts() {
    let ask = |at| Node { debug_ask: Some(DebugAsk { at, on: true }), ..Node::default() };
    assert!(fresh(&Node::default(), &ask(1)) && fresh(&ask(1), &ask(2)));
    assert!(!fresh(&ask(2), &ask(2)) && !fresh(&ask(2), &Node::default()));
}

#[test]
fn a_tunnel_or_a_public_address_is_not_near() {
    assert!(["tun0", "wg0", "tailscale0", "ProtonVPN", "ppp0"].iter().all(|name| tunnel(name)));
    assert!(!["wlan0", "enp1s0", "eth0", "Wi-Fi", "Ethernet"].iter().any(|name| tunnel(name)));
    assert!(["Check Point Virtual Network Adapter For Endpoint VPN Client", "TAP-Windows Adapter V9", "WireGuard Tunnel"].iter().all(|about| tunnel(about)));
    for (kind, remote) in [("network", "8.8.8.8:8533"), ("gateway", "gateway"), ("p2p", "192.168.1.4:1"), ("bluetooth", "aa")] {
        assert!(!is_near(&Link::new(Medium { kind, name: kind.into() }, kind.into(), remote.into(), true)), "{kind}");
    }
}
