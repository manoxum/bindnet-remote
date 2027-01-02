//! Quando o PIN não sai daqui, e quando não se sabe como correu.
use super::*;

/// Nada sai daqui sem a oferta verdadeira, e de agora.
#[tokio::test]
async fn the_pin_only_goes_to_the_pinned_helper() {
    let mut lock = Lock::new("identidade").await;
    lock.says(OPEN).await;
    let old = lock.ready().await.message().to_vec();
    assert_eq!(lock.answers(old.clone()).await.len(), 1);
    assert!(lock.says(PIN).await.is_empty());
    let request = ASKED.take();
    assert!(lock.lies(old).await.is_empty() && ASKED.take().is_empty(), "uma oferta antiga não leva o PIN");
    let other = Identity::generate().unwrap().0;
    let false_one = Ready::new(&other, vec![], Attempts::default(), &request[0], Instant::now()).unwrap();
    assert_eq!(lock.lies(false_one.message().to_vec()).await, [Told::Identity.write()]);
    assert!(ASKED.take().is_empty());
}

#[tokio::test]
async fn what_cannot_be_known_is_said() {
    let mut lock = Lock::new("duvida").await;
    lock.says(OPEN).await;
    ASKED.take();
    assert_eq!(lock.answers(vec![]).await, [Told::Silent.write()], "não se manda autorizar quem já pode estar autorizado");
    lock.opens().await;
    assert!(lock.types(Outcome::Untried).await.is_empty());
    ASKED.take();
    assert_eq!(lock.answers(vec![]).await, [Told::Untried(0).write()]);
    for dropped in [false, true] {
        lock.opens().await;
        lock.says(PIN).await;
        let offer = lock.ready().await.message().to_vec();
        lock.answers(offer).await;
        assert_eq!(ASKED.take().len(), 1);
        if dropped {
            look(&lock.0.a, |hub| hub.drop_out(ID)).await;
            assert_eq!(lock.told(), [Told::Unknown.write()]);
        } else {
            assert_eq!(lock.answers(vec![]).await, [Told::Unknown.write()]);
        }
    }
}

#[tokio::test]
async fn it_stays_in_the_same_network() {
    let mut lock = Lock::new("longe").await;
    lock.opens().await;
    lock.says(PIN).await;
    let offer = lock.ready().await.message().to_vec();
    NEAR.set(false);
    assert_eq!(lock.answers(offer).await, [Told::Far.write()], "a ligação mudou com o PIN já escrito");
    assert_eq!(lock.says(OPEN).await, [Told::Far.write()]);
    assert!(ASKED.take().is_empty());
}

#[tokio::test]
async fn whoever_stopped_or_has_no_word_does_not_try() {
    let mut lock = Lock::new("parado").await;
    // «Parar» com a janela aberta: diz-se, e nada sai.
    look(&lock.0.a, |hub| hub.peers.get_mut(ID).unwrap().stopped = true).await;
    assert_eq!(lock.says(OPEN).await, [Told::Silent.write()]);
    assert!(ASKED.take().is_empty());
    look(&lock.0.a, |hub| hub.peers.get_mut(ID).unwrap().stopped = false).await;
    std::fs::remove_file(lock.0.dir.join("uac").join(format!("{ID}.word"))).unwrap();
    assert_eq!(lock.says(OPEN).await, [Told::Unlinked.write()]);
    assert!(ASKED.take().is_empty());
}

/// O canal do ajudante pode fechar-se já com o PIN entregue: ninguém responde.
#[tokio::test]
async fn silence_is_never_a_wrong_pin() {
    let mut lock = Lock::new("silencio").await;
    let pass = |seconds| {
        move |hub: &mut Hub| {
            hub.peers.get_mut(ID).unwrap().bolt.aged(Duration::from_secs(seconds));
            hub.uac_view_tick();
        }
    };
    lock.says(OPEN).await;
    look(&lock.0.a, pass(9)).await;
    assert_eq!(lock.told(), [Told::Silent.write()]);
    assert_eq!(lock.says(PIN).await, [Told::Silent.write()], "a janela nunca fica sem resposta");
    lock.late().await;
    lock.opens().await;
    assert!(lock.types(Outcome::Untried).await.is_empty());
    look(&lock.0.a, pass(9)).await;
    assert_eq!(lock.told(), [Told::Untried(0).write()], "o PIN saiu daqui: não se diz o contrário");
    lock.shuts().await;
    lock.opens().await;
    lock.says(PIN).await;
    let offer = lock.ready().await.message().to_vec();
    lock.answers(offer).await;
    look(&lock.0.a, pass(19)).await;
    assert!(lock.told().is_empty());
    look(&lock.0.a, pass(1)).await;
    assert_eq!(lock.told(), [Told::Unknown.write()]);
}
