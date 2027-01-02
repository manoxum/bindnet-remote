//! O PIN de quem projeta, do lado do Windows: a quem se deixa passar, e a quem volta cada resposta. O ajudante é a fingir.
use bindnet_uac::lock::{ASK_SIZE, OFFER_SIZE, REPLY_SIZE, REQUEST_SIZE};

use super::unseen::watching;
use super::*;
use crate::hub::uac::{ASKED, AUTHORIZED, HELPER, NEAR, TOLD};
use crate::wire::frames::UNLOCK_PIN;

async fn look<T: Send + 'static>(computer: &Computer, ask: impl FnOnce(&mut Hub) -> T + Send + 'static) -> T {
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| _ = send.send(ask(hub)))));
    receive.await.unwrap()
}

/// Os tamanhos do que chegou ao ajudante e do que se disse a quem controla.
fn seen() -> (Vec<usize>, Vec<usize>) {
    (ASKED.take().iter().map(Vec::len).collect(), TOLD.take().iter().map(|(_, message)| message.len()).collect())
}

async fn start() -> (Computer, Computer, super::unseen::Shown) {
    let (a, b, shown) = watching().await;
    AUTHORIZED.set(vec![[3; 32]]);
    HELPER.set(true);
    NEAR.set(true);
    seen();
    look(&b, |hub| hub.peers.get_mut(ID).unwrap().trust.theirs = Some([3; 32])).await;
    (a, b, shown)
}

async fn says(a: &Computer, size: usize) {
    look(a, move |hub| hub.peers[ID].links.send(UNLOCK_PIN, vec![1; size])).await;
    settle().await;
}

#[tokio::test]
async fn each_answer_goes_back_in_order() {
    let (a, b, _shown) = start().await;
    says(&a, REQUEST_SIZE).await;
    b.input(Input::Unlock(Some(vec![0; OFFER_SIZE])));
    settle().await;
    assert_eq!(seen(), (vec![REQUEST_SIZE], vec![OFFER_SIZE]));
    says(&a, ASK_SIZE).await;
    b.input(Input::Unlock(Some(vec![0; REPLY_SIZE])));
    settle().await;
    assert_eq!(seen(), (vec![ASK_SIZE], vec![REPLY_SIZE]));
    // Ninguém perguntou nada.
    b.input(Input::Unlock(Some(vec![0; REPLY_SIZE])));
    settle().await;
    assert_eq!(seen(), (vec![], vec![]));
}

#[tokio::test]
async fn one_who_may_not_or_asks_too_much_hears_no() {
    let (a, b, _shown) = start().await;
    for size in [0, 1, REQUEST_SIZE + 1, ASK_SIZE + 1] {
        says(&a, size).await;
        assert_eq!(seen(), (vec![], vec![0]), "{size}");
    }
    for _ in 0..3 {
        says(&a, REQUEST_SIZE).await;
    }
    assert_eq!(seen(), (vec![REQUEST_SIZE; 2], vec![0]));
    b.input(Input::Unlock(None));
    settle().await;
    assert_eq!(seen(), (vec![], vec![0; 2]), "o canal fechou");
    HELPER.set(false);
    says(&a, REQUEST_SIZE).await;
    assert_eq!(seen(), (vec![], vec![0]), "sem ajudante");
    HELPER.set(true);
    NEAR.set(false);
    says(&a, REQUEST_SIZE).await;
    assert_eq!(seen(), (vec![], vec![0]), "de longe");
    for what in ["ver", "janela", "controlar", "extra", "chave"] {
        let (a, b, _shown) = start().await;
        look(&b, move |hub| {
            let peer = hub.peers.get_mut(ID).unwrap();
            match what {
                "ver" => peer.showing = None,
                "janela" => peer.windowed = true,
                "controlar" => peer.node.view_only = true,
                "extra" => peer.monitor = true,
                _ => peer.trust.theirs = Some([9; 32]),
            }
        })
        .await;
        says(&a, ASK_SIZE).await;
        assert_eq!(seen(), (vec![], vec![0]), "{what}");
    }
}

/// Com o PIN já entregue, não se diz que não foi aceite: pode ter sido escrito.
#[tokio::test]
async fn a_pin_in_the_air_is_never_called_refused() {
    let (a, b, _shown) = start().await;
    says(&a, ASK_SIZE).await;
    b.input(Input::Unlock(None));
    settle().await;
    assert_eq!(seen(), (vec![ASK_SIZE], vec![]));
    // Saiu a meio: a resposta não vai para quem voltou a entrar.
    says(&a, ASK_SIZE).await;
    look(&b, |hub| hub.unlock_left(ID)).await;
    b.input(Input::Unlock(Some(vec![0; REPLY_SIZE])));
    settle().await;
    assert_eq!(seen(), (vec![ASK_SIZE], vec![]));
}
