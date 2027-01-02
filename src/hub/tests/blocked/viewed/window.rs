//! O que chega à janela de quem vê, e o que ela pode mandar.
use super::*;
use crate::wire::frames::UAC_SEEN;
use crate::wire::pane::Pane;

pub(super) fn panes(shown: &mut Shown) -> Vec<Pane> {
    let mut found = vec![];
    while let Ok(message) = shown.try_recv() {
        let data = message.into_data();
        if data[0] == UAC_SEEN {
            found.push(Pane::read(&data[1..]).expect("a janela tem de o saber ler"));
        }
    }
    found
}

impl Case {
    /// O que a janela manda, pelos mesmos bytes.
    async fn window_says(&self, data: Vec<u8>) {
        look(&self.a, move |hub| hub.uac_replied(ID, &data)).await;
        settle().await;
    }

    pub(super) async fn seen(&mut self) -> (Talk, Screen) {
        panes(&mut self.shown);
        let (mut talk, mut screen) = (self.joined().await, Screen::default());
        self.turn(&mut talk, &mut screen).await;
        (talk, screen)
    }
}

#[tokio::test]
async fn the_window_gets_the_picture_and_its_end() {
    let mut case = Case::new("janela-certa").await;
    let (talk, _) = case.seen().await;
    let got = panes(&mut case.shown);
    let [Pane::Picture { number: 1, width: 456, height: 376, word, pixels, .. }] = &got[..] else { panic!("{got:?}") };
    assert_eq!((word.as_str(), pixels.len()), ("girassol", 456 * 376 * 3));
    assert_eq!(pixels[7 * 3..8 * 3], [1, 0, 0]);
    case.b.input(Input::UacView(talk.end(Instant::now()).unwrap()));
    settle().await;
    assert_eq!(panes(&mut case.shown), [Pane::Gone]);
}

/// Só quem carregou fica na dúvida, e só se o ajudante não chegou a dizer que o pedido saiu. Um caso por teste: o
/// anterior ainda a fechar mexia no que o seguinte lê.
async fn ends(answered: bool, dropped: bool, expected: Pane) {
    let mut case = Case::new(&format!("duvida-{answered}-{dropped}")).await;
    case.seen().await;
    panes(&mut case.shown);
    if answered {
        case.window_says(Reply::Press(1, Key::Enter).write()).await;
    }
    // O outro fechou o canal, ou caiu a ligação toda.
    look(&case.a, move |hub| if dropped { hub.drop_out(ID) } else { hub.node_uac_view(ID, &[]) }).await;
    assert_eq!(panes(&mut case.shown), [expected]);
    assert!(!case.sees().await);
}

#[tokio::test]
async fn closed_without_an_answer_it_just_goes() {
    ends(false, false, Pane::Gone).await;
}

#[tokio::test]
async fn closed_after_an_answer_the_result_is_unknown() {
    ends(true, false, Pane::Unknown).await;
}

#[tokio::test]
async fn a_lost_link_takes_the_prompt_away() {
    ends(false, true, Pane::Gone).await;
}

#[tokio::test]
async fn a_lost_link_after_an_answer_leaves_the_result_unknown() {
    ends(true, true, Pane::Unknown).await;
}

/// Acabar o acordo também o tira da janela.
#[tokio::test]
async fn losing_the_agreement_takes_the_prompt_away() {
    let mut case = Case::new("acordo").await;
    case.seen().await;
    panes(&mut case.shown);
    look(&case.a, |hub| hub.lose(ID)).await;
    assert_eq!(panes(&mut case.shown), [Pane::Gone]);
}

/// «Respondo lá»: o mesmo pedido não volta a aparecer aqui.
#[tokio::test]
async fn a_prompt_left_for_there_does_not_come_back() {
    let mut case = Case::new("la").await;
    case.seen().await;
    panes(&mut case.shown);
    // Mesmo tendo carregado antes: quem vai responder lá não fica na dúvida.
    case.window_says(Reply::Press(1, Key::Enter).write()).await;
    case.window_says(Reply::Leave.write()).await;
    assert_eq!(panes(&mut case.shown), [Pane::Gone]);
    case.b.input(Input::UacView(vec![]));
    settle().await;
    forwarded();
    case.offer.again(&case.helper).unwrap();
    case.offered().await;
    assert!(forwarded().is_empty() && !case.sees().await);
}

/// A página do navegador, uma janela nova que não o disse, sem palavra, parado, ou outro ajudante.
#[tokio::test]
async fn nothing_is_shown_where_it_should_not_be() {
    for what in ["navegador", "palavra", "parado", "identidade"] {
        let mut case = Case::new(&format!("nada-{what}")).await;
        panes(&mut case.shown);
        let file = |kind| case.dir.join("uac").join(format!("{ID}.{kind}"));
        match what {
            "palavra" => std::fs::write(file("word"), "duas palavras").unwrap(),
            "identidade" => std::fs::write(file("pin"), [5; 32]).unwrap(),
            _ => {
                look(&case.a, move |hub| {
                    let peer = hub.peers.get_mut(ID).unwrap();
                    if what == "parado" { peer.stopped = true } else { peer.window.as_mut().unwrap().0 = 2 }
                })
                .await
            }
        }
        case.offered().await;
        assert!(forwarded().is_empty() && !case.sees().await, "{what}");
        assert_eq!(panes(&mut case.shown), if what == "identidade" { vec![Pane::Identity] } else { vec![] }, "{what}");
    }
}

/// Parado a meio, larga-se; e o que a janela mande depois não chega lá.
#[tokio::test]
async fn stopping_ends_it_and_nothing_more_passes() {
    let mut case = Case::new("para").await;
    case.seen().await;
    look(&case.a, |hub| hub.peers.get_mut(ID).unwrap().stopped = true).await;
    case.window_says(Reply::Press(1, Key::Enter).write()).await;
    assert!(forwarded().iter().all(Option::is_none), "nenhum gesto passou");
    sleep(Duration::from_millis(900)).await;
    assert!(!case.sees().await);
}
