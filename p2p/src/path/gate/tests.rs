use std::net::{IpAddr, Ipv4Addr};

use tokio::net::UdpSocket;

use super::*;

const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

async fn port() -> (UdpSocket, SocketAddr) {
    let socket = UdpSocket::bind((HERE, 0)).await.unwrap();
    let address = socket.local_addr().unwrap();
    (socket, address)
}

/// Só passa o que vem do outro nó; depois do encontro, só de onde ele já provou estar.
#[tokio::test]
async fn nothing_from_anyone_else_reaches_the_library() {
    let (_near, near) = port().await;
    let (_far, far) = port().await;
    let (_stranger, stranger) = port().await;
    let (mine, theirs) = (Key::new([1; 32], [2; 32]).unwrap(), Key::new([2; 32], [1; 32]).unwrap());
    let gate = Gate::new(Sockets::open(&|_| true).unwrap(), mine, vec![near, far]);
    assert_eq!((gate.admit(near, b"quic"), gate.admit(stranger, b"quic")), (Some(near), None));
    gate.settle(near);
    let ask = theirs.ask(1);
    // Um pacote verdadeiro, guardado e repetido por outra pessoa, não lhe abre a porta.
    assert_eq!((gate.admit(stranger, &ask), gate.admit(stranger, b"quic")), (None, None));
    assert_eq!(gate.admit(far, b"quic"), None, "anunciado, mas ainda não provou");
    assert_eq!(gate.admit(far, &ask), None, "uma batida nunca segue para a biblioteca");
    assert_eq!(gate.admit(far, b"quic"), Some(near), "outro caminho, o mesmo nome");
}
