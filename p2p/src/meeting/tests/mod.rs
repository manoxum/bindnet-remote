use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UdpSocket;
use tokio::time::{Instant, sleep};

use super::*;
use crate::quic::keys::GESTURES;

mod nat;

const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// Este computador nunca é um endereço aceite em ROUTES: nos ensaios põe-se à mão.
async fn side() -> (Meeting, Routes) {
    let meeting = Meeting::prepare("", &["192.0.2.1".parse().unwrap()], true, &|_| true).await.unwrap();
    let mut routes = meeting.routes(1);
    routes.addresses = vec![SocketAddr::new(HERE, meeting.sockets.port(&HERE).unwrap())];
    (meeting, routes)
}

#[tokio::test]
async fn two_sides_meet_and_open_more_connections() {
    let ((a, for_b), (b, for_a)) = (side().await, side().await);
    let (a, b) = tokio::join!(a.join(&for_a, true), b.join(&for_b, false));
    let (mut a, mut b) = (a.ok().unwrap(), b.ok().unwrap());
    let data: Vec<u8> = (0..300_000u32).map(|n| n as u8).collect();
    let mut back = vec![0; data.len()];
    let (sent, read) = tokio::join!(a.stream.write_all(&data), b.stream.read_exact(&mut back));
    assert!(sent.is_ok() && read.is_ok() && back == data);
    b.stream.write_all(b"ola").await.unwrap();
    assert_eq!(a.stream.read_u8().await.unwrap(), b'o');
    assert!(a.flows && b.flows);
    let (x, y) = tokio::join!(a.bond.pair(), b.bond.pair());
    let (x, y) = (x.unwrap(), y.unwrap());
    x.0.send_datagram(vec![7].into()).unwrap();
    assert_eq!(y.0.read_datagram().await.unwrap()[..], [7]);
    let more = timeout(Duration::from_millis(300), a.bond.open(GESTURES)).await;
    assert!(!matches!(more, Ok(Ok(_))), "não entra mais ninguém");
}

/// Um router que dá outra porta para cada destino: o endereço de ROUTES não serve, e aprende-se o
/// verdadeiro pelo que ele próprio manda.
#[tokio::test]
async fn an_address_that_was_not_announced_is_learned() {
    let ((a, for_b), (b, mut for_a)) = (side().await, side().await);
    let nobody = UdpSocket::bind((HERE, 0)).await.unwrap();
    for_a.addresses = vec![nobody.local_addr().unwrap()];
    let (a, b) = tokio::join!(a.join(&for_a, true), b.join(&for_b, false));
    assert!(a.is_ok() && b.is_ok());
}

/// Quem não mostra o certificado anunciado não entra, e o motivo diz-se.
#[tokio::test]
async fn the_wrong_certificate_is_not_let_in() {
    let ((a, for_b), (b, mut for_a)) = (side().await, side().await);
    for_a.certificate = [9; 32];
    let start = Instant::now();
    let (a, b) = tokio::join!(a.join(&for_a, true), b.join(&for_b, false));
    assert_eq!((a.err(), b.err()), (Some(Reason::NoStun), Some(Reason::NoStun)));
    assert!(start.elapsed() < Duration::from_secs(10));
}

/// Pacotes de um endereço que ninguém anunciou não chegam à biblioteca, nem antes nem depois.
#[tokio::test]
async fn strangers_are_dropped_before_quic() {
    let ((a, for_b), (b, for_a)) = (side().await, side().await);
    let stranger = UdpSocket::bind((HERE, 0)).await.unwrap();
    let doors = [for_a.addresses[0], for_b.addresses[0]];
    // Um começo de ligação QUIC a sério, noutra versão: quem o ouvisse respondia.
    let mut opening = vec![0xc0, 0x1a, 0x2a, 0x3a, 0x4a, 8, 1, 2, 3, 4, 5, 6, 7, 8, 0];
    opening.resize(1200, 0);
    let shout = async {
        for _ in 0..200 {
            for door in doors {
                let _ = stranger.send_to(&opening, door).await;
                let _ = stranger.send_to(&[0; crate::path::knock::SIZE], door).await;
            }
            sleep(Duration::from_millis(2)).await;
        }
    };
    let (a, b, ()) = tokio::join!(a.join(&for_a, true), b.join(&for_b, false), shout);
    assert!(a.is_ok() && b.is_ok());
    assert!(stranger.try_recv(&mut [0; 1500]).is_err(), "alguém respondeu");
}
