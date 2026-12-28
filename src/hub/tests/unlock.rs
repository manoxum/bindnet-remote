//! Voltar a entrar num celular cujo ecrã se apagou.
use super::phone::{phone, shares};
use super::*;
use crate::hub::unlock::Step;
use crate::link::Link;
use crate::phone::Phone;
use crate::wire::frames::UNLOCK;
use crate::wire::messages::Greeting;

/// O ecrã apagou: nada se vê nem se mexe até os dois PINs, e o do cabo não é atalho.
#[tokio::test]
async fn a_dark_screen_asks_for_both_secrets_in_order() {
    let greet = |gate: &str, locked| Greeting { gate: gate.into(), locked, accepts: gate.is_empty() && !locked, ..shares() };
    let (mut peer, link) = phone("network", greet("abc", true));
    peer.phone = Some(Phone::fake("x", unbounded_channel().0));
    peer.phone_screen = Some((1080, 2400));
    peer.barred = true;
    assert_eq!((peer.step(), peer.reachable(), peer.visible()), (Some(Step::Entry), None, true));
    peer.enter(br#"{"secret":"2580"}"#);
    let sent = sent(&link).await;
    assert!(sent.contains(r#""entry":"abc""#) && !sent.contains("2580"), "o PIN do Bindnet nunca vai pela rede: {sent}");
    // Cortar a rede do app não abre o caminho do cabo.
    peer.greeting = None;
    assert_eq!((peer.by_adb().is_some(), peer.reachable()), (true, None));
    (peer.barred, peer.greeting) = (false, Some(greet("", true)));
    assert_eq!((peer.step(), peer.reachable().is_some()), (Some(Step::Device), true), "pelo cabo escreve-se no próprio ecrã");
    peer.enter(br#"{"secret":"1234"}"#);
    let sent = self::sent(&link).await;
    assert!(sent.contains(r#""device":"1234""#), "{sent}");
    // Sem PIN no aparelho não há segundo passo.
    peer.greeting = Some(greet("", false));
    assert_eq!(peer.step(), None);
}

async fn sent(link: &Link) -> String {
    let next = async { String::from_utf8(link.queued_data(UNLOCK).await).unwrap() };
    tokio::time::timeout(Duration::from_secs(30), next).await.unwrap()
}
