use super::*;
use crate::link::Medium;

fn link(kind: &'static str, remote: &str) -> std::sync::Arc<Link> {
    Link::new(Medium { kind, name: kind.into() }, kind.into(), remote.into(), true)
}

#[test]
fn only_the_cable_bluetooth_and_the_house_are_near() {
    for (kind, remote, near) in
        [("usb", "", true), ("bluetooth", "aa", true), ("network", "8.8.8.8:1", false), ("p2p", "192.168.1.4:1", false), ("gateway", "gateway", false)]
    {
        let link = link(kind, remote);
        assert_eq!((Scope::Local.reaches(Some(&link)), Scope::No.reaches(Some(&link)), Scope::Internet.reaches(Some(&link))), (near, false, true), "{kind}");
    }
    assert!(!Scope::Local.reaches(None));
}

/// O que decide numa rede é o mesmo que no diagnóstico: um endereço de casa não chega.
#[test]
fn a_house_address_follows_the_card_it_leaves_by() {
    for remote in ["192.168.1.4:1", "10.3.3.3:1", "127.0.0.1:1"] {
        let link = link("network", remote);
        assert_eq!(Scope::Local.reaches(Some(&link)), debug::is_near(&link), "{remote}");
    }
}

/// Um acordo novo com o mesmo nó tem outra chave, e por isso outra marca; a marca não mostra a chave.
#[test]
fn each_agreement_has_its_own_mark() {
    assert_eq!(agreement("antes"), agreement("antes"));
    assert_ne!(agreement("antes"), agreement("agora"));
    assert!(agreement("antes").len() == 32 && !agreement("antes").contains("antes"));
}
