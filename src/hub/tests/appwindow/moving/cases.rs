//! Cada destino do visor arrastado: a origem, um terceiro com acordo, sem ele, e um par antigo.
use super::*;
use crate::hub::appwindow::REFUSED;
use crate::wire::frames::{ENTER, MOTION};

#[tokio::test(start_paused = true)]
async fn dragging_the_viewer_to_the_origin_only_ends_the_mirror() {
    let mut three = three(true).await;
    drag_viewer(&three, Side::Right).await;
    assert!(infos(&mut three.shown).iter().any(|info| info.contains("close")));
    let _ = three.a.events.send(Event::Viewer(Viewed::Closed { node: ID.into(), window: 1 }));
    settle().await;
    assert_eq!(who(&three.b).await, (false, false, false));
    assert!(!look(&three.t, |hub| hub.peers[TO_T].frameless).await);
}

#[tokio::test(start_paused = true)]
async fn an_agreed_third_computer_gets_it_directly_and_the_previous_one_lets_go() {
    let mut three = three(true).await;
    drag_viewer(&three, Side::Left).await;
    // Até o novo pedir a imagem, o anterior continua a ver.
    assert_eq!(who(&three.b).await, (true, false, false));
    assert!(look(&three.t, |hub| hub.peers[TO_T].frameless && !hub.peers[TO_T].borrowed).await);
    t_views(&three.t).await;
    assert_eq!(who(&three.b).await, (false, true, false));
    assert!(infos(&mut three.shown).iter().any(|info| info.contains("close")));
}

#[tokio::test(start_paused = true)]
async fn without_an_agreement_the_person_is_asked_and_refusal_keeps_the_mirror() {
    let mut three = three(false).await;
    drag_viewer(&three, Side::Left).await;
    assert!(look(&three.b, |hub| hub.asking_consent()).await);
    // Com a pergunta à vista, quem controla de fora não lhe toca.
    three.b.did();
    from_viewer(&three.a, BUTTON, code(272, true));
    settle().await;
    assert_eq!(three.b.did(), []);
    answer(&three.b, false).await;
    assert_eq!(who(&three.b).await, (true, false, false));
    assert!(!look(&three.t, |hub| hub.peers[TO_T].frameless).await);
    assert!(infos(&mut three.shown).iter().any(|info| info.contains(REFUSED)));
    // Pedir logo outra vez não volta a perguntar.
    drag_viewer(&three, Side::Left).await;
    assert!(!look(&three.b, |hub| hub.asking_consent()).await);
}

#[tokio::test(start_paused = true)]
async fn silence_refuses_and_a_late_yes_does_nothing() {
    let three = three(false).await;
    drag_viewer(&three, Side::Left).await;
    tokio::time::sleep(std::time::Duration::from_secs(25)).await;
    answer(&three.b, true).await;
    assert_eq!(who(&three.b).await, (true, false, false));
    assert!(!look(&three.t, |hub| hub.peers[TO_T].frameless).await);
}

#[tokio::test(start_paused = true)]
async fn a_lent_window_takes_only_window_gestures_and_ends_with_the_mirror() {
    let mut three = three(false).await;
    drag_viewer(&three, Side::Left).await;
    answer(&three.b, true).await;
    assert!(look(&three.t, |hub| hub.peers[TO_T].borrowed).await);
    t_views(&three.t).await;
    assert_eq!(who(&three.b).await, (false, true, true));
    three.b.did();
    // Entrar e andar pelo ecrã não faz parte do empréstimo.
    for kind in [ENTER, MOTION] {
        let _ = three.b.events.send(Event::Frame { node: TO_T.into(), kind, data: vec![0; 8] });
    }
    from_t(&three.t, POINTER, vec![0, 1, 0, 1]);
    from_t(&three.t, BUTTON, code(272, true));
    from_t(&three.t, KEY, code(30, true));
    settle().await;
    assert_eq!(three.b.did(), [Act::Button(272, true), Act::Key(30, true)]);
    let _ = three.t.events.send(Event::Viewer(Viewed::Closed { node: TO_T.into(), window: 9 }));
    settle().await;
    let did = three.b.did();
    assert!(did.contains(&Act::Button(272, false)) && did.contains(&Act::Key(30, false)), "{did:?}");
    assert_eq!(who(&three.b).await, (false, false, false));
}

#[tokio::test(start_paused = true)]
async fn an_older_origin_is_not_asked_and_says_why() {
    let mut three = three(true).await;
    let _ = three.a.events.send(Event::Look(Box::new(|hub| hub.peers.get_mut(ID).unwrap().greeting.as_mut().unwrap().can.window_moves = false)));
    drag_viewer(&three, Side::Left).await;
    assert!(infos(&mut three.shown).iter().any(|info| info.contains("Atualize")));
    assert_eq!(who(&three.b).await, (true, false, false));
    assert!(!look(&three.t, |hub| hub.peers[TO_T].frameless).await);
}
