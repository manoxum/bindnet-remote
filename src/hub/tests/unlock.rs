//! Voltar a entrar num celular cujo ecrã se apagou.
use super::phone::{phone, shares};
use super::*;
use crate::link::Link;
use crate::phone::Phone;
use crate::wire::frames::UNLOCK;
use crate::wire::messages::Greeting;

/// O ecrã apagou: nada se vê nem se mexe até ao PIN do Bindnet, e o cabo não é atalho.
#[tokio::test]
async fn a_dark_screen_asks_for_the_bindnet_secret() {
    let greet = |gate: &str| Greeting { gate: gate.into(), accepts: gate.is_empty(), ..shares() };
    let (mut peer, link) = phone("network", greet("abc"));
    peer.phone = Some(Phone::fake("x", unbounded_channel().0));
    peer.phone_screen = Some((1080, 2400));
    assert!(!peer.meet(greet("abc")));
    assert_eq!((peer.asks(), peer.reachable(), peer.visible()), (true, None, true));
    peer.enter(br#"{"secret":"2580"}"#);
    let sent = sent(&link).await;
    assert!(sent.contains(r#""entry":"abc""#) && !sent.contains("2580"), "o PIN do Bindnet nunca vai pela rede: {sent}");
    // Cortar a rede do app não abre o caminho do cabo.
    peer.greeting = None;
    assert_eq!((peer.by_adb().is_some(), peer.reachable()), (true, None));
    // Certo: mexe-se logo, para a pessoa desbloquear o aparelho no ecrã dele.
    assert!(peer.meet(greet("")), "estava fechado: a imagem volta sozinha");
    assert_eq!((peer.asks(), peer.reachable().is_some()), (false, true));
}

async fn sent(link: &Link) -> String {
    let next = async { String::from_utf8(link.queued_data(UNLOCK).await).unwrap() };
    tokio::time::timeout(Duration::from_secs(30), next).await.unwrap()
}
