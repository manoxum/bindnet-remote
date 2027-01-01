use std::sync::Arc;

use futures_util::FutureExt;

use super::{Link, Media, Medium, Rules, Session, Set};
use crate::wire::frames::{CLIPBOARD, HELLO, KEY, MOTION, PONG, ROUTES, SHOW_MONITOR, VIEW};

fn link(kind: &'static str) -> Arc<Link> {
    Link::new(Medium { kind, name: kind.into() }, kind.into(), kind.into(), true)
}

fn media(names: &[&str]) -> Media {
    Media::mine(&names.iter().map(|name| name.to_string()).collect::<Vec<_>>())
}

fn used(set: &Set, session: Session) -> Option<&'static str> {
    set.of(session).map(|link| link.medium.kind)
}

#[tokio::test]
async fn each_session_keeps_to_its_media() {
    let set = Set::new(true);
    set.accept(Rules { control: media(&["usb"]), display: media(&["network", "gateway"]) });
    assert!(set.add(link("usb")) && set.add(link("network")) && !set.add(link("bluetooth")));
    assert_eq!((used(&set, Session::Control), used(&set, Session::Display)), (Some("usb"), Some("network")));
    // O que chega por um meio que a sessão não aceita não vale.
    assert!(set.admits(KEY, &[], "usb") && !set.admits(MOTION, &[], "network"));
    assert!(set.admits(VIEW, br#"{"extend":true}"#, "network") && !set.admits(VIEW, br#"{"extend":false}"#, "network"));
    assert!(set.admits(SHOW_MONITOR, &[], "gateway") && set.admits(HELLO, &[], "usb") && !set.admits(HELLO, &[], "bluetooth"));
    // O outro nó também decide.
    set.respect(Rules { control: media(&["network"]), display: Media::ALL });
    assert_eq!((used(&set, Session::Control), used(&set, Session::Display)), (None, Some("network")));
    assert!(!set.send(KEY, vec![0, 30, 1]) && set.send(HELLO, vec![]));
}

#[tokio::test]
async fn a_medium_no_longer_accepted_closes_at_once() {
    let set = Set::new(true);
    let (cable, internet) = (link("network"), link("gateway"));
    assert!(set.add(cable.clone()) && set.add(internet.clone()));
    // Antes de o outro se apresentar não se sabe se o gateway pode levar a sessão.
    assert_eq!(set.links().len(), 1);
    set.respect(Rules::ALL);
    // A internet só leva dados pesados sem outro canal.
    assert!(set.spare(None).iter().all(|route| Arc::ptr_eq(&route.link, &cable)));
    set.accept(Rules::only(media(&["gateway"])));
    assert!(!cable.alive() && internet.alive());
    assert_eq!(used(&set, Session::Display), Some("gateway"));
}

#[test]
fn without_a_choice_nothing_goes_through_the_internet() {
    assert!(!Media::mine(&[]).has("gateway") && Media::mine(&[]).has("usb"));
    assert!(Media::theirs(&[]).has("gateway"));
    assert_eq!(media(&["usb", "gateway"]).names(), ["gateway", "usb"]);
    // Uma versão antiga não conhece a internet direta; quem não escolheu nada aqui aceita-a.
    assert!(Media::mine(&[]).has("p2p") && !Media::theirs(&[]).has("p2p"));
}

/// Com só a internet direta aceite, o gateway apresenta os dois e não leva mais nada, nem num
/// sentido nem no outro.
#[tokio::test]
async fn a_gateway_that_only_introduces_carries_no_session() {
    let set = Set::new(true);
    set.accept(Rules::only(media(&["p2p"])));
    let gateway = link("gateway");
    assert!(set.add(gateway.clone()) && !set.add(link("network")));
    for theirs in [Rules::only(media(&["p2p"])), Rules::ALL] {
        set.respect(theirs);
        assert!(set.links().is_empty() && set.bulk().is_empty());
        assert!(set.of(Session::Control).is_none() && set.of(Session::Display).is_none());
        let passes: Vec<u8> = (0..=255).filter(|kind| set.admits(*kind, &[], "gateway")).collect();
        assert_eq!(passes, [HELLO, ROUTES]);
        assert!(!set.send(KEY, vec![0, 30, 1]) && !set.send(CLIPBOARD, b"segredo".to_vec()) && set.send(HELLO, vec![]));
        for kind in (0..=255).filter(|kind| *kind != HELLO) {
            gateway.send(kind, vec![]);
            gateway.send_media(kind, vec![], usize::MAX);
            gateway.send_bulk(kind, vec![]);
        }
        let left: Vec<u8> = std::iter::from_fn(|| gateway.queued().now_or_never()).collect();
        assert_eq!(left, [HELLO, ROUTES, ROUTES, ROUTES]);
    }
    // Do outro lado é que não se aceita o gateway: vale o mesmo para o que sai daqui.
    set.accept(Rules::ALL);
    set.respect(Rules::only(media(&["p2p"])));
    assert!(set.links().is_empty());
    gateway.send(KEY, vec![0, 30, 1]);
    assert!(gateway.queue.next().now_or_never().is_none());
}

#[tokio::test]
async fn the_direct_channel_takes_over_from_the_gateway() {
    let set = Set::new(true);
    set.respect(Rules::ALL);
    let (gateway, direct) = (link("gateway"), link("p2p"));
    assert!(set.add(gateway.clone()));
    assert_eq!(used(&set, Session::Control), Some("gateway"));
    assert!(set.add(direct.clone()));
    assert_eq!(used(&set, Session::Control), Some("gateway"), "ainda não respondeu");
    direct.ask();
    let (_, ping) = direct.queue.next().await;
    direct.arrived(PONG, ping, &mut |_, _| {});
    assert_eq!(used(&set, Session::Control), Some("p2p"));
    assert!(set.spare(None).iter().all(|route| Arc::ptr_eq(&route.link, &direct)));
    // Caiu: a sessão continua pelo gateway.
    direct.close();
    assert_eq!(used(&set, Session::Control), Some("gateway"));
}

/// No arranque cada canal já leva uma apresentação: a nova tem de ser a última em todos, ou a antiga
/// chegava depois por outro caminho e ficava a valer.
#[tokio::test]
async fn a_new_introduction_is_the_last_word_on_every_link() {
    let set = Set::new(true);
    let links = [link("network"), link("usb"), link("p2p"), link("gateway")];
    for link in &links {
        assert!(set.add(link.clone()));
        link.send(HELLO, b"antiga".to_vec());
    }
    set.introduce(b"nova");
    for link in &links {
        let said: Vec<_> = std::iter::from_fn(|| link.queue.between(1 << 20, false)).collect();
        assert_eq!(said, [(HELLO, b"antiga".to_vec()), (HELLO, b"nova".to_vec())], "{}", link.medium.kind);
    }
}
