//! Quem só vê o ecrã fica a saber que há um UAC ou o bloqueio à frente, que a imagem não mostra.
use super::*;
use crate::screen::viewer::Screen;
use crate::wire::frames::VIEW_INFO;

pub type Shown = tokio::sync::mpsc::Receiver<tokio_tungstenite::tungstenite::Message>;

/// `a` tem a janela aberta e `b` está a mostrar-lhe o ecrã; ninguém controla.
pub async fn watching() -> (Computer, Computer, Shown) {
    let (a, b) = pair(("send", "receive")).await;
    let (screen, shown) = Screen::blank();
    let _ = a.events.send(Event::Look(Box::new(|hub| hub.peers.get_mut(ID).unwrap().window = Some((1, screen)))));
    let _ = b.events.send(Event::Look(Box::new(|hub| {
        hub.peers.get_mut(ID).unwrap().showing = Some(crate::hub::Task::spawn(std::future::pending()));
    })));
    settle().await;
    (a, b, shown)
}

fn told(shown: &mut Shown) -> Vec<u64> {
    let mut found = vec![];
    while let Ok(message) = shown.try_recv() {
        let data = message.into_data();
        if data[0] == VIEW_INFO {
            found.extend(serde_json::from_slice::<serde_json::Value>(&data[1..]).unwrap()["unseen"].as_u64());
        }
    }
    found
}

#[tokio::test]
async fn whoever_only_watches_is_told_while_it_lasts() {
    let (_a, b, mut shown) = watching().await;
    b.input(Input::Blocked(Barrier::Window));
    settle().await;
    assert!(told(&mut shown).is_empty(), "uma janela de administrador vê-se na imagem");
    b.input(Input::Blocked(Barrier::Secure));
    settle().await;
    assert_eq!(told(&mut shown)[0], 4);
    sleep(Duration::from_millis(1100)).await;
    assert!(told(&mut shown).contains(&4), "repete-se: uma janela aberta a meio também fica a saber");
    b.input(Input::Blocked(Barrier::None));
    settle().await;
    assert_eq!(told(&mut shown).last(), Some(&0));
    sleep(Duration::from_millis(1100)).await;
    assert!(told(&mut shown).is_empty(), "sem nada à frente não se diz nada");
}

/// Com o acesso ligado no Windows, o agente não chega a dizer que o ecrã seguro está à frente.
#[tokio::test]
async fn the_helper_answering_the_prompt_does_not_hide_the_notice() {
    for (mark, told_first) in [(1, true), (4, true), (3, false)] {
        let (_a, b, mut shown) = watching().await;
        b.input(Input::Uac([mark].into_iter().chain([7; 16]).collect()));
        settle().await;
        assert_eq!(told(&mut shown).first() == Some(&4), told_first, "marca {mark}");
        b.input(Input::Uac(vec![]));
        settle().await;
        assert_eq!(told(&mut shown).last() == Some(&0), told_first);
    }
}

/// O celular tomava o aviso por uma imagem de tamanho zero.
#[tokio::test]
async fn one_who_cannot_read_it_gets_nothing() {
    let (_a, b, mut shown) = watching().await;
    let _ = b.events.send(Event::Look(Box::new(|hub| {
        hub.peers.get_mut(ID).unwrap().greeting.as_mut().unwrap().can.shows_unseen = false;
    })));
    b.input(Input::Blocked(Barrier::Secure));
    settle().await;
    assert!(told(&mut shown).is_empty());
}

/// Uma janela emprestada não é o ecrã: não se conta que o computador está bloqueado.
#[tokio::test]
async fn one_who_was_lent_a_window_gets_nothing() {
    let (_a, b, mut shown) = watching().await;
    let _ = b.events.send(Event::Look(Box::new(|hub| hub.peers.get_mut(ID).unwrap().windowed = true)));
    b.input(Input::Blocked(Barrier::Secure));
    settle().await;
    assert!(told(&mut shown).is_empty());
}
