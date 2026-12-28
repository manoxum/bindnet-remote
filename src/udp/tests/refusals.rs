//! O que não passa para UDP, e o que se deita fora.
use std::net::SocketAddr;
use std::time::Duration;

use bindnet_p2p::quic::keys::Own;
use tokio::time::{sleep, timeout};

use super::{HERE, over_udp, pair, sides, until};
use crate::udp::session::meet;
use crate::udp::socket::open;
use crate::wire::frames::{KEY, UDP_ANSWER, UDP_OFFER, VIDEO};
use crate::wire::messages::encode;
use bindnet_p2p::near::offer::Offer;
use bindnet_p2p::near::pictures;
use bindnet_p2p::near::socket::Wire;

#[tokio::test]
async fn a_node_that_does_not_know_stays_on_tcp() {
    let [(a, ..), (b, heard, _)] = pair(false).await;
    sleep(Duration::from_millis(300)).await;
    a.send(KEY, vec![0, 30, 1]);
    until(|| !heard.0.lock().unwrap().iter().all(|(_, (kind, _))| *kind != KEY)).await;
    assert!(!over_udp(&a) && !over_udp(&b) && heard.0.lock().unwrap().iter().all(|(udp, (kind, _))| !udp && *kind != UDP_OFFER));
}

/// Respostas partidas, ou de uma porta onde ninguém responde (UDP bloqueado): fica tudo em TCP.
#[tokio::test]
async fn a_blocked_or_broken_answer_stays_on_tcp() {
    let (silent, key) = (open(HERE, &HERE, 0).unwrap(), Own::new().unwrap().public);
    let nobody = encode(&Offer::new(silent.local_addr().unwrap().port(), &key));
    for answer in [b"{".to_vec(), br#"{"port":80,"key":""}"#.to_vec(), vec![0xff; 4096], nobody] {
        let [(a, ..), (b, heard, _)] = sides(true, false).await;
        until(|| heard.0.lock().unwrap().iter().any(|(_, (kind, _))| *kind == UDP_OFFER)).await;
        b.send(UDP_ANSWER, answer);
        a.send(KEY, vec![0, 30, 1]);
        until(|| heard.0.lock().unwrap().iter().any(|(_, (kind, _))| *kind == KEY)).await;
        sleep(Duration::from_millis(200)).await;
        assert!(!over_udp(&a) && a.links().len() == 1);
    }
}

/// Um fluxo de imagem partido perde-se sozinho; o seguinte lê-se.
#[tokio::test]
async fn a_broken_picture_stream_is_dropped() {
    let (one, two) = (Own::new().unwrap(), Own::new().unwrap());
    let (a, b) = (open(HERE, &HERE, 0).unwrap(), open(HERE, &HERE, 0).unwrap());
    let ends = (a.local_addr().unwrap(), b.local_addr().unwrap());
    let (a, b) = (Wire::new(a, ends.1).await.unwrap(), Wire::new(b, ends.0).await.unwrap());
    let (rtt, for_a, for_b) = (Duration::from_millis(10), two.fingerprint(), one.fingerprint());
    let (a, b) = tokio::join!(meet(a, ends.1, one, for_a, true, rtt), meet(b, ends.0, two, for_b, false, rtt));
    let (a, b, (arrived, mut frames)) = (a.unwrap(), b.unwrap(), tokio::sync::mpsc::channel(4));
    let send = async {
        for bytes in [&[1, 0xff, 0xff, 0xff, 0xff, VIDEO][..], &[1, 0, 0, 0, 0, VIDEO], &[1, 0, 0, 0, 2, KEY, 1], &[1, 0, 0], &[1, 0, 0, 0, 2, VIDEO, 1]] {
            let mut stream = a.pictures.open_uni().await.unwrap();
            stream.write_all(bytes).await.unwrap();
            stream.finish().unwrap();
            sleep(Duration::from_millis(20)).await;
        }
        frames.recv().await
    };
    tokio::select! {
        _ = pictures::receive(&b.pictures, arrived) => panic!("a ligação caiu"),
        frame = send => assert_eq!(frame, Some((VIDEO, vec![1]))),
    }
}

/// Quem não tem a chave trocada pelo canal autenticado não entra, de nenhum dos lados.
#[tokio::test]
async fn another_key_is_refused_both_ways() {
    for wrong in [true, false] {
        let (one, two, other) = (Own::new().unwrap(), Own::new().unwrap(), Own::new().unwrap());
        let (a, b) = (open(HERE, &HERE, 0).unwrap(), open(HERE, &HERE, 0).unwrap());
        let ends: (SocketAddr, SocketAddr) = (a.local_addr().unwrap(), b.local_addr().unwrap());
        let (a, b) = (Wire::new(a, ends.1).await.unwrap(), Wire::new(b, ends.0).await.unwrap());
        let (for_a, for_b) = if wrong { (other.fingerprint(), one.fingerprint()) } else { (two.fingerprint(), other.fingerprint()) };
        let rtt = Duration::from_millis(10);
        let (dialed, accepted) = tokio::join!(meet(a, ends.1, one, for_a, true, rtt), meet(b, ends.0, two, for_b, false, rtt));
        assert!(accepted.is_err(), "quem atende não aceita");
        if let Ok(session) = dialed {
            // Quem liga só sabe da recusa do outro um instante depois.
            timeout(Duration::from_secs(1), session.gestures.closed()).await.expect("continuou aberta");
        }
    }
}
