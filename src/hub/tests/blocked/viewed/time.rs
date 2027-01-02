//! O tempo de um pedido, quando a ligação cai a meio e volta.
use super::window::panes;
use super::*;
use crate::wire::pane::Pane;

/// Há quanto tempo se vê o pedido, depois de cair aos 100 s e voltar com o mesmo ou com outro.
async fn back(same: bool) -> u8 {
    let mut case = Case::new(&format!("tempo-{same}")).await;
    case.seen().await;
    look(&case.a, |hub| hub.peers.get_mut(ID).unwrap().aged(100)).await;
    case.b.input(Input::UacView(vec![]));
    settle().await;
    forwarded();
    if same {
        case.offer.again(&case.helper).unwrap();
    } else {
        case.challenge = challenge().unwrap().to_vec();
        case.offer = Offer::new(&case.helper, &case.challenge, AUTHORIZED.with_borrow(Clone::clone), Instant::now()).unwrap();
    }
    case.seen().await;
    let Some(Pane::Picture { age, .. }) = panes(&mut case.shown).pop() else { panic!("devia ver-se outra vez") };
    age
}

#[tokio::test]
async fn the_same_prompt_keeps_its_time() {
    assert!(back(true).await >= 100);
}

#[tokio::test]
async fn another_prompt_starts_over() {
    assert!(back(false).await < 100);
}
