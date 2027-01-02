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

#[test]
fn what_is_not_saved_leaves_nothing_behind() {
    let dir = std::env::temp_dir().join(format!("bindnet-por-onde-{}", std::process::id()));
    assert!(keep_scope(&dir, "a", "k", Scope::Internet) && scope(&dir, "a", "k") == Scope::Internet);
    // O nome onde se escreve está ocupado por uma pasta: não se consegue guardar.
    std::fs::create_dir_all(dir.join("uac/a.view.novo")).unwrap();
    assert!(!keep_scope(&dir, "a", "k", Scope::Local));
    assert_eq!(scope(&dir, "a", "k"), Scope::No);
    assert!(keep_scope(&dir, "a", "k", Scope::No) && keep_scope(&dir, "nunca", "k", Scope::No));
    let _ = std::fs::remove_dir_all(dir);
}

/// O acordo acabou com o agente parado e fez-se outro com o mesmo nó: o ficheiro ficou, mas é do anterior.
#[test]
fn a_new_agreement_never_inherits_the_choice() {
    let dir = std::env::temp_dir().join(format!("bindnet-por-onde-acordo-{}", std::process::id()));
    assert!(keep_scope(&dir, "a", "antes", Scope::Internet));
    let file = dir.join("uac/a.view");
    assert_eq!((scope(&dir, "a", "antes"), scope(&dir, "a", "agora")), (Scope::Internet, Scope::No));
    assert!(!std::fs::read_to_string(&file).unwrap().contains("antes"));
    // Sem dizer de que acordo é, não vale.
    std::fs::write(&file, "internet").unwrap();
    assert_eq!(scope(&dir, "a", "antes"), Scope::No);
    let _ = std::fs::remove_dir_all(dir);
}
