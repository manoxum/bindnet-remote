//! Internet direta de ponta a ponta entre dois computadores, com sockets verdadeiros.
use super::*;
use crate::ipc::NodeStatus;
use crate::wire::pacts::Pact;

fn node(mode: &str, issuer: bool, media: &[&str]) -> Node {
    let media: Vec<String> = media.iter().map(|name| name.to_string()).collect();
    let side = if issuer { "right" } else { "" };
    Node {
        id: ID.into(),
        key: super::agreement::key(),
        name: "nó".into(),
        mode: mode.into(),
        issuer,
        enabled: issuer,
        side: side.into(),
        control_media: media.clone(),
        display_media: media,
        ..Node::default()
    }
}

async fn look<T: Send + 'static>(computer: &Computer, look: impl FnOnce(&mut Hub) -> T + Send + 'static) -> T {
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| drop(send.send(look(hub))))));
    receive.await.unwrap()
}

async fn status(computer: &Computer) -> (Option<crate::ipc::DirectStatus>, Vec<&'static str>) {
    let read = |hub: &mut Hub| {
        hub.tell(true);
        let NodeStatus { p2p, links, .. } = &hub.told.nodes[ID];
        (*p2p, links.iter().map(|link| link.kind).collect())
    };
    look(computer, read).await
}

/// Um acordo que já falou a versão nova: a internet direta só se oferece a esses. Sozinhos, estes
/// ensaios dependiam de outro o ter feito primeiro.
fn known(computer: &Computer) {
    Pact::of(&computer.node.secret().unwrap()).settle();
}

/// Só pela internet direta aceite: o gateway apresenta, e pode fechar a seguir.
#[tokio::test]
async fn two_computers_meet_through_the_gateway_and_no_longer_need_it() {
    if crate::net::interfaces::physical().iter().all(|interface| !interface.ip().is_ipv4()) {
        return eprintln!("sem placa de rede: não se ensaia");
    }
    let a = Computer::new(node("send", true, &["p2p"]), 2000.0).await;
    let mut b = Computer::new(node("receive", false, &["p2p"]), 1000.0).await;
    known(&a);
    connect_by(&a, &b, "gateway").await;
    let (direct, links) = status(&a).await;
    assert!(links.is_empty() && direct.is_none_or(|direct| direct.state == "connecting"), "{direct:?} {links:?}");
    let mut open = false;
    for _ in 0..100 {
        sleep(Duration::from_millis(100)).await;
        let both = [status(&a).await, status(&b).await];
        open = both.iter().all(|(direct, links)| direct.is_some_and(|direct| direct.state == "connected") && *links == ["p2p", "p2p"]);
        if open {
            break;
        }
    }
    assert!(open, "{:?} {:?}", status(&a).await, status(&b).await);

    // Fecha o gateway, como faz o painel quando já não faz falta.
    for computer in [&a, &b] {
        look(computer, |hub| hub.peers[ID].links.close_medium("gateway")).await;
    }
    sleep(Duration::from_millis(200)).await;
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
    a.input(Input::Motion(300.0, 10.0));
    a.input(Input::Key(29, true));
    sleep(Duration::from_millis(300)).await;
    let did = b.did();
    assert!(did.ends_with(&[Act::Motion(300.0, 10.0), Act::Key(29, true)]), "{did:?}");
    assert_eq!(status(&b).await.0.map(|direct| direct.state), Some("connected"));
}

/// Quem não conhece a internet direta fica como estava, e o painel diz porquê.
#[tokio::test]
async fn an_old_version_goes_on_through_the_gateway() {
    let a = Computer::new(node("send", true, &["p2p", "gateway"]), 2000.0).await;
    let b = Computer::new(node("receive", false, &["gateway"]), 1000.0).await;
    known(&a);
    connect_by(&a, &b, "gateway").await;
    sleep(Duration::from_millis(1500)).await;
    let (direct, links) = status(&a).await;
    assert_eq!((direct.unwrap().reason, links), (Some("old_peer"), vec!["gateway"]));
}
