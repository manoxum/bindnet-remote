//! Quem não pode ver, e o que acaba com a conversa.
use super::*;

/// O nó fica trancado, sem mais nada mudar.
fn lock(hub: &mut Hub) {
    let mut node = hub.peers[ID].node.clone();
    node.session = Some(Default::default());
    hub.session.locks.restrict(&mut [node], 1);
    assert!(hub.session.locks.held(ID));
}

/// Sem ver este ecrã, sem poder controlar, sem chave autorizada, sem onde mostrar, só com um
/// monitor extra ou trancado: nem recebe a oferta.
#[tokio::test]
async fn one_who_may_not_see_it_is_offered_nothing() {
    for what in ["ver", "janela", "controlar", "chave", "mostrar", "extra", "trancado"] {
        let case = Case::new(what).await;
        look(&case.b, move |hub| {
            if what == "trancado" {
                return lock(hub);
            }
            let peer = hub.peers.get_mut(ID).unwrap();
            match what {
                "extra" => peer.monitor = true,
                "ver" => peer.showing = None,
                "janela" => peer.windowed = true,
                "controlar" => peer.node.mode = "send".into(),
                "chave" => peer.trust.theirs = Some([9; 32]),
                _ => peer.greeting.as_mut().unwrap().can.shows_uac = false,
            }
        })
        .await;
        case.offered().await;
        assert!(forwarded().is_empty() && !case.sees().await, "{what}");
    }
}

/// Outra identidade no lugar da que se fixou, ou nenhuma: não se mostra nada, e o ajudante não recebe resposta.
#[tokio::test]
async fn another_helper_is_not_believed() {
    for pin in [None, Some([5; 32])] {
        let case = Case::new(&format!("identidade-{}", pin.is_some())).await;
        let file = case.dir.join("uac").join(format!("{ID}.pin"));
        match pin {
            Some(key) => std::fs::write(file, key).unwrap(),
            None => std::fs::remove_file(file).unwrap(),
        }
        case.offered().await;
        assert!(forwarded().is_empty() && look(&case.a, |hub| hub.peers[ID].view.is_none()).await);
    }
}

/// Respostas que o ajudante não aceita, ou de outro tamanho: não se volta a oferecer a quem as deu.
#[tokio::test]
async fn one_who_answers_nonsense_is_not_offered_again() {
    for size in [1, HELLO_SIZE, 1 << 20] {
        let case = Case::new(&format!("disparate-{size}")).await;
        let (challenge, offer) = (case.challenge.clone(), case.offer.message().to_vec());
        look(&case.b, move |hub| {
            hub.uac_view_here(challenge);
            hub.uac_view_here(offer);
            hub.uac_view_answered(ID, vec![7; size]);
        })
        .await;
        // A resposta verdadeira vem logo atrás desta, e pode já ter passado também.
        let passed = forwarded().into_iter().next();
        assert_eq!(passed, (size == HELLO_SIZE).then(|| Some(vec![7; size])), "{size}");
        case.b.input(Input::UacView(vec![]));
        settle().await;
        forwarded();
        case.offered().await;
        assert!(forwarded().is_empty(), "{size}");
    }
}

/// O que se perde, se troca ou se tira a meio acaba com a conversa dos dois lados; a seguinte tem chaves novas.
#[tokio::test]
async fn a_changed_piece_ends_it_and_another_may_start() {
    broken(false).await;
}

#[tokio::test]
async fn a_lost_piece_ends_it_and_another_may_start() {
    broken(true).await;
}

async fn broken(lost: bool) {
    {
        let mut case = Case::new(&format!("pedaço-{lost}")).await;
        let (mut talk, mut screen) = (case.joined().await, Screen::default());
        let mut first = talk.next(Instant::now(), &mut screen).unwrap().unwrap();
        first[30] ^= 1;
        if !lost {
            case.b.input(Input::UacView(first));
        }
        if let Some(next) = talk.next(Instant::now(), &mut screen).unwrap() {
            case.b.input(Input::UacView(next));
        } else {
            sleep(Duration::from_millis(250)).await;
            case.b.input(Input::UacView(talk.next(Instant::now(), &mut screen).unwrap().unwrap()));
        }
        settle().await;
        assert!(!case.sees().await);
        assert_eq!(forwarded(), [None], "fecha o canal, para o ajudante oferecer outra");
        case.b.input(Input::UacView(vec![]));
        case.offer.again(&case.helper).unwrap();
        let mut talk = case.joined().await;
        case.turn(&mut talk, &mut screen).await;
        assert!(case.sees().await);
    }
}

/// Deixou de poder controlar, ficou trancado, ou fechou a janela, com o pedido à vista: acaba em menos de um segundo.
#[tokio::test]
async fn losing_the_right_or_the_window_ends_it() {
    for what in ["direito", "janela", "trancado"] {
        let mut case = Case::new(&format!("perde-{what}")).await;
        let (mut talk, mut screen) = (case.joined().await, Screen::default());
        case.turn(&mut talk, &mut screen).await;
        assert!(case.sees().await);
        match what {
            "janela" => look(&case.a, |hub| hub.peers.get_mut(ID).unwrap().window = None).await,
            "trancado" => look(&case.b, lock).await,
            _ => look(&case.b, |hub| hub.peers.get_mut(ID).unwrap().node.view_only = true).await,
        }
        sleep(Duration::from_millis(900)).await;
        assert!(!case.sees().await);
        assert_eq!(forwarded().last(), Some(&None));
    }
}
