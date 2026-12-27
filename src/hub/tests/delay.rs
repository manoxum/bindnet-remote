//! Quanto demora um gesto de um só controlador, da moldura cifrada à fila do sistema. Corre igual
//! numa versão anterior, para comparar: `cargo test --release gesture_delay -- --ignored --nocapture`.
use std::time::Instant as Clock;

use super::*;
use crate::wire::frames::{BUTTON, HELLO, POINTER, code};

#[tokio::test]
#[ignore = "medição, não ensaio"]
async fn gesture_delay() {
    let node = Node { id: ID.into(), key: "11".repeat(32), name: "Sala".into(), mode: "receive".into(), screen: true, ..Node::default() };
    let mut host = Computer::new(node.clone(), 1000.0).await;
    let theirs = node.secret().unwrap();
    let mine = conn::Secret { issuer: true, ..theirs.clone() };
    let (near, far) = duplex(64 << 10);
    let (dialed, accepted) = tokio::join!(conn::dial(Box::new(near), NETWORK, &mine), conn::accept(Box::new(far), |_| Some(theirs.clone())));
    let ((mut from_host, mut writer), (reader, to_guest, ..)) = (dialed.unwrap(), accepted.unwrap());
    let medium = Medium { kind: "network", name: "Cabo".into() };
    let link = Connected { node: mine.id, reader, writer: to_guest, medium, path: "p".into(), remote: "r".into(), dialed: false, ends: None, flows: None };
    let _ = host.events.send(Event::Connected(Box::new(link)));
    tokio::spawn(async move { while from_host.read().await.is_ok() {} });
    writer.write(HELLO, br#"{"name":"n","os":"linux","cursors":true}"#).await.unwrap();
    let mut took = [vec![], vec![]];
    for step in 0..40_000u16 {
        let (which, kind, data) = match step % 4 {
            0 => (1, BUTTON, code(272, true).to_vec()),
            1 => (1, BUTTON, code(272, false).to_vec()),
            _ => (0, POINTER, [step.to_be_bytes(), step.to_be_bytes()].concat()),
        };
        let start = Clock::now();
        writer.write(kind, &data).await.unwrap();
        host.acts.recv().await.unwrap();
        took[which].push(start.elapsed().as_nanos() as f64 / 1e3);
    }
    for (label, mut all) in ["mover", "clicar"].into_iter().zip(took) {
        all.sort_by(f64::total_cmp);
        println!("{label}: mediana {:.1} us, p95 {:.1} us", all[all.len() / 2], all[all.len() * 95 / 100]);
    }
}
