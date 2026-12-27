use std::sync::Arc;
use std::time::Duration;

use tokio::time::advance;

use super::{Link, Medium, Session, Set};
use crate::wire::frames::{AUDIO, MOTION};

fn link(name: &str) -> Arc<Link> {
    let medium = Medium { kind: "network", name: name.into() };
    Link::new(medium, name.into(), name.into(), true)
}

#[tokio::test(start_paused = true)]
async fn a_quiet_link_loses_its_turn_and_files_leave_the_control_medium() {
    let set = Set::new(true);
    let (cable, radio) = (link("cabo"), link("radio"));
    assert!(set.add(cable.clone()) && set.add(radio.clone()));
    let control = set.of(Session::Control).unwrap();
    let other = if Arc::ptr_eq(&control, &cable) { radio } else { cable };
    // Parado, os ficheiros usam os dois ao mesmo tempo.
    assert_eq!(set.bulk().len(), 2);
    assert!(set.send(MOTION, vec![0; 8]));
    let routes = set.bulk();
    assert!(routes.len() == 1 && Arc::ptr_eq(&routes[0].link, &other) && !routes[0].shared);
    // O ping do cabo fica sem resposta; o do rádio não.
    control.ask();
    other.ask();
    advance(Duration::from_millis(600)).await;
    other.touch();
    assert!(Arc::ptr_eq(&set.of(Session::Control).unwrap(), &other), "o canal calado perde a vez");
    assert!(control.alive(), "mas não se fecha logo");
}

#[tokio::test(start_paused = true)]
async fn bluetooth_carries_files_only_as_a_last_resort() {
    let set = Set::new(true);
    let radio = Link::new(Medium { kind: "bluetooth", name: "Bluetooth".into() }, "bluetooth".into(), "b".into(), true);
    let cable = link("cabo");
    set.add(radio.clone());
    assert!(Arc::ptr_eq(&set.spare(None)[0].link, &radio));
    set.add(cable.clone());
    let routes = set.spare(Some("cabo"));
    // Partilhar o cabo com o controle é mais rápido do que o Bluetooth livre.
    assert!(routes.len() == 1 && routes[0].shared && Arc::ptr_eq(&routes[0].link, &cable));
    cable.close();
    assert!(Arc::ptr_eq(&set.spare(None)[0].link, &radio));
}

#[tokio::test(start_paused = true)]
async fn services_give_way_to_sound_on_its_own() {
    let set = Set::new(true);
    let direct = Link::new(Medium { kind: "p2p", name: "Internet direta".into() }, "p2p".into(), "p".into(), true);
    set.add(direct.clone());
    assert_eq!(set.taken_or_playing(), None, "parado, os serviços podem usar tudo");
    direct.send_media(AUDIO, vec![0; 100], 1 << 20);
    // Sem imagem nem gestos, só os serviços reparam no som.
    assert_eq!(set.taken(), None);
    let taken = set.taken_or_playing();
    let routes = set.spare(taken.as_deref());
    assert!(routes.len() == 1 && routes[0].shared, "a mesma ligação, com folga para o som");
    advance(Duration::from_secs(4)).await;
    assert_eq!(set.taken_or_playing(), None, "calado o som, voltam a ter tudo");
}
