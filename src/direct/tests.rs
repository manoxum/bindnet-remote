use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;

use super::{Rendezvous, Site};
use crate::link::{Link, Medium, Progress, Rules, Set};
use crate::net::{Connected, interfaces};
use crate::wire::conn::Secret;
use crate::wire::frames::{HELLO, KEY, ROUTES};

type Opened = tokio::sync::mpsc::UnboundedReceiver<Connected>;

fn side(issuer: bool, flows: bool, key: u8) -> (Arc<Link>, Arc<Set>, Rendezvous, Opened) {
    let gateway = Link::new(Medium { kind: "gateway", name: "g".into() }, "g".into(), "g".into(), issuer);
    let links = Set::new(issuer);
    links.respect(Rules::ALL);
    assert!(links.add(gateway.clone()));
    let (opened, waiting) = unbounded_channel();
    let connected = Box::new(move |link| drop(opened.send(link)));
    let secret = Secret { id: [7; 16], key: [key; 32], issuer };
    let site = Site { gateway: gateway.clone(), links: links.clone(), secret, stun: Arc::new(Mutex::default()), flows, connected };
    (gateway, links, Rendezvous::start(site), waiting)
}

/// O que um gateway leva de um lado para o outro. `old`: do lado de lá reescrevem-se só os campos do
/// contrato, como faz o app.
async fn carry(from: &Link, to: &Rendezvous, old: bool) {
    loop {
        let (kind, data) = from.queue.next().await;
        assert!(kind == ROUTES || kind == HELLO, "{kind}");
        let mut routes: serde_json::Value = serde_json::from_slice(&data).unwrap();
        if old {
            routes.as_object_mut().unwrap().remove("flows");
        }
        to.receive(b"{}");
        to.receive(routes.to_string().as_bytes());
    }
}

async fn meet(flows: (bool, bool), old: bool, keys: (u8, u8)) -> Option<[(Connected, Arc<Set>); 2]> {
    let (ga, sa, ra, mut a) = side(true, flows.0, keys.0);
    let (gb, sb, rb, mut b) = side(false, flows.1, keys.1);
    let both = async { [(a.recv().await.unwrap(), sa.clone()), (b.recv().await.unwrap(), sb.clone())] };
    tokio::select! {
        both = timeout(Duration::from_secs(12), both) => both.ok(),
        _ = carry(&ga, &rb, old) => None,
        _ = carry(&gb, &ra, old) => None,
    }
}

fn offline() -> bool {
    interfaces::physical().iter().all(|interface| !interface.ip().is_ipv4())
}

#[tokio::test]
async fn separate_flows_only_when_both_know_them() {
    if offline() {
        return eprintln!("sem placa de rede: não se ensaia");
    }
    for (flows, old, expected) in [((true, true), false, true), ((true, false), false, false), ((false, true), false, false), ((true, true), true, false)] {
        let [(mut a, sa), (mut b, _)] = meet(flows, old, (1, 1)).await.expect("não se encontraram");
        assert_eq!((a.flows.is_some(), b.flows.is_some()), (expected, expected), "{flows:?} {old}");
        assert!(a.dialed && !b.dialed && a.medium.kind == "p2p" && a.path == b.path);
        // Sem fluxos separados, tudo passa pelo canal principal.
        a.writer.write(KEY, b"abc").await.unwrap();
        assert_eq!(b.reader.read().await.unwrap(), (KEY, b"abc".to_vec()));
        b.writer.write(KEY, b"def").await.unwrap();
        assert_eq!(a.reader.read().await.unwrap(), (KEY, b"def".to_vec()));
        assert_eq!(sa.direct(), Some(Progress::Connected));
    }
}

/// Quem está no gateway pode trocar os ROUTES, mas não prova o acordo.
#[tokio::test]
async fn without_the_shared_key_nothing_opens() {
    if offline() {
        return;
    }
    assert!(meet((true, true), false, (1, 2)).await.is_none());
}
