use std::sync::Arc;

use super::{Link, Media, Medium, Rules, Session, Set};
use crate::wire::frames::{HELLO, KEY, MOTION, SHOW_MONITOR, VIEW};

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
}
