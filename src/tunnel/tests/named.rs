//! O túnel dos serviços só leva ao nginx o que abre com o nome do canal dos emparelhados.
use std::time::Duration;

use tokio::time::timeout;

use super::super::{Target, Tunnel};
use super::{MB, collect, echo, road};

const DIRECT: &str = "mesh-direct.bindnet.internal";

/// Um ClientHello mínimo com este nome.
fn hello(name: &str) -> Vec<u8> {
    let sized = |width: usize, body: Vec<u8>| [body.len().to_be_bytes()[8 - width..].to_vec(), body].concat();
    let entry = [vec![0], sized(2, name.as_bytes().to_vec())].concat();
    let extension = [vec![0, 0], sized(2, sized(2, entry))].concat();
    let body = [vec![3; 34], sized(1, vec![]), sized(2, vec![0x13, 2]), sized(1, vec![0]), sized(2, extension)].concat();
    [vec![22, 3, 1], sized(2, [vec![1], sized(3, body)].concat())].concat()
}

/// Abre uma ligação pelo túnel, envia `first` aos bocados e devolve o que voltou do serviço.
async fn through(first: Vec<u8>) -> Option<Vec<u8>> {
    let target = Target { address: echo().await, tls_name: Some(DIRECT) };
    let (phone, computer) = (Tunnel::new(false, target), Tunnel::new(true, target));
    tokio::spawn(phone.clone().pump());
    tokio::spawn(computer.clone().pump());
    let _cable = road("cabo", 10 * MB, 1, &phone, &computer).await;
    let (id, mut arriving) = phone.open();
    for part in first.chunks(7) {
        if !phone.write(id, part.to_vec()).await {
            return None;
        }
    }
    phone.finish(id);
    let back = timeout(Duration::from_secs(8), collect(&phone, id, &mut arriving)).await.expect("a ligação ficou pendurada");
    (!back.is_empty()).then_some(back)
}

#[tokio::test]
async fn the_name_of_paired_nodes_gets_through_whole() {
    let sent = [hello(DIRECT), b"o resto da conversa".to_vec()].concat();
    assert_eq!(through(sent.clone()).await, Some(sent));
}

#[tokio::test]
async fn any_other_opening_never_reaches_the_service() {
    assert_eq!(through(hello("loja.a.bnet.com")).await, None);
    assert_eq!(through(b"GET / HTTP/1.1\r\nHost: loja.a.bnet.com\r\n\r\n".to_vec()).await, None);
    // Quem abre e não chega a dizer o nome fica sem ligação ao fim do prazo.
    assert_eq!(through(hello(DIRECT)[..40].to_vec()).await, None);
}
