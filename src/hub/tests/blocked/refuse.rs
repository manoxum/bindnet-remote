//! «Abortar pedido» na janela: recusa um UAC e mais nada, mesmo sem o rato estar lá.
use super::unseen::{Shown, watching};
use super::*;
use crate::hub::uac::{AUTHORIZED, keys};
use crate::wire::frames::UAC_REFUSE;
use bindnet_uac::{Gesture, Key, Signer, refuses};

const PROMPT: u8 = 1;

fn challenge(mark: u8) -> Vec<u8> {
    [mark].into_iter().chain([7; 16]).collect()
}

/// Uma por teste: dois ao mesmo tempo a criar a mesma chave liam-na a meio.
fn folder() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("bindnet-recusa-janela-{}-{:?}", std::process::id(), std::thread::current().id()))
}

fn with_keys(computer: &Computer) {
    let dir = folder();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| hub.dir = dir)));
}

/// A chave que `a` usa fica conhecida e autorizada em `b`.
async fn authorize(a: &Computer, b: &Computer) {
    with_keys(a);
    settle().await;
    let dir = folder();
    let key = keys::identity(&dir, ID).unwrap().public();
    AUTHORIZED.with_borrow_mut(|keys| *keys = vec![key]);
    let _ = b.events.send(Event::Look(Box::new(move |hub| hub.peers.get_mut(ID).unwrap().trust.theirs = Some(key))));
    settle().await;
}

fn offered(shown: &mut Shown) -> Vec<u8> {
    let mut found = vec![];
    while let Ok(message) = shown.try_recv() {
        let data = message.into_data();
        if data[0] == UAC_REFUSE {
            found.push(data[1]);
        }
    }
    found
}

#[tokio::test]
async fn whoever_watches_may_refuse_a_prompt_and_nothing_else() {
    for (mark, offers) in [(PROMPT, true), (3, false), (4, false)] {
        let (a, b, mut shown) = watching().await;
        authorize(&a, &b).await;
        b.input(Input::Uac(challenge(mark)));
        settle().await;
        assert_eq!(offered(&mut shown).contains(&1), offers, "marca {mark}");
        sleep(Duration::from_millis(1100)).await;
        assert_eq!(offered(&mut shown).contains(&1), offers, "repete-se: uma janela aberta a meio também fica a saber");
        b.input(Input::Uac(vec![]));
        settle().await;
        assert_ne!(offered(&mut shown).last(), Some(&1), "acabou: o botão sai");
    }
}

/// A autorização dada a outro computador não serve a este: sem ela o botão aparecia e não fazia nada.
#[tokio::test]
async fn one_who_was_not_authorized_is_not_offered_the_button() {
    let (a, b, mut shown) = watching().await;
    authorize(&a, &b).await;
    AUTHORIZED.with_borrow_mut(|keys| *keys = vec![[9; 32]]);
    b.input(Input::Uac(challenge(PROMPT)));
    sleep(Duration::from_millis(1200)).await;
    assert!(!offered(&mut shown).contains(&1));
    // Com a chave na lista passa a poder. No Windows a lista lê-se quando o pedido aparece: vale no seguinte.
    let _ = b.events.send(Event::Look(Box::new(|hub| {
        let key = hub.peers[ID].trust.theirs.unwrap();
        AUTHORIZED.with_borrow_mut(|keys| keys.push(key));
    })));
    sleep(Duration::from_millis(1200)).await;
    assert!(offered(&mut shown).contains(&1));
}

/// As chaves dizem-se sozinhas ao apresentar-se, também num emparelhamento acabado de fazer.
#[tokio::test]
async fn a_new_pair_tells_its_key_without_being_asked() {
    let (a, b) = pair(("send", "receive")).await;
    settle().await;
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = a.events.send(Event::Look(Box::new(move |hub| _ = send.send(hub.peers[ID].trust.mine))));
    let mine = receive.await.unwrap();
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = b.events.send(Event::Look(Box::new(move |hub| _ = send.send(hub.peers[ID].trust.theirs))));
    assert_eq!((mine.is_some() || !cfg!(windows), receive.await.unwrap()), (true, mine));
}

/// Quem só pode ver, e a quem só se emprestou uma janela, não recusa nada.
#[tokio::test]
async fn one_who_may_not_control_is_offered_nothing() {
    for windowed in [false, true] {
        let (a, b, mut shown) = watching().await;
        authorize(&a, &b).await;
        let _ = b.events.send(Event::Look(Box::new(move |hub| {
            let peer = hub.peers.get_mut(ID).unwrap();
            if windowed { peer.windowed = true } else { peer.node.mode = "send".into() }
        })));
        b.input(Input::Uac(challenge(PROMPT)));
        settle().await;
        assert!(!offered(&mut shown).contains(&1));
    }
}

/// O que o Windows deixa passar de quem só vê: o Escape, e nunca o Enter, o rato ou outra coisa.
#[tokio::test]
async fn only_an_escape_passes_without_the_mouse_there() {
    let (_a, b, _shown) = watching().await;
    let dir = std::env::temp_dir().join(format!("bindnet-recusa-{}", std::process::id()));
    let key = keys::identity(&dir, ID).unwrap().public();
    let _ = b.events.send(Event::Look(Box::new(move |hub| hub.peers.get_mut(ID).unwrap().trust.theirs = Some(key))));
    b.input(Input::Uac(challenge(PROMPT)));
    settle().await;
    let mut signer = Signer::answer(keys::identity(&dir, ID).unwrap(), &challenge(PROMPT)).ok().unwrap();
    let passes_now = async |message: Vec<u8>| {
        let (send, receive) = tokio::sync::oneshot::channel();
        let _ = b.events.send(Event::Look(Box::new(move |hub| _ = send.send(hub.only_refuses(ID, &message)))));
        receive.await.unwrap()
    };
    AUTHORIZED.with_borrow_mut(Vec::clear);
    assert!(!passes_now(signer.sign(Gesture::Key(Key::Escape, true))).await, "sem autorização nem chega ao ajudante");
    AUTHORIZED.with_borrow_mut(|keys| *keys = vec![keys::identity(&dir, ID).unwrap().public()]);
    for (gesture, passes) in [
        (Gesture::Key(Key::Escape, true), true),
        (Gesture::Key(Key::Escape, false), true),
        (Gesture::Key(Key::Enter, true), false),
        (Gesture::Key(Key::Tab, true), false),
        (Gesture::Button(0, true), false),
        (Gesture::Move(1, 1), false),
    ] {
        let message = signer.sign(gesture);
        assert_eq!(refuses(&message), passes, "{gesture:?}");
        assert_eq!(passes_now(message).await, passes, "{gesture:?}");
    }
    assert!(!refuses(&[]) && !refuses(&[2; 10]));
    let _ = std::fs::remove_dir_all(dir);
}

/// Na conversa entre o agente e a janela, cada número quer dizer uma só coisa, e o que se diz é igual dos dois lados.
#[test]
fn the_window_reads_the_same_number() {
    use crate::screen::viewer::{DROP_KEY, DROP_SENT, WINDOW_STATE};
    assert!(![crate::wire::frames::PATH, WINDOW_STATE, DROP_KEY, DROP_SENT].contains(&UAC_REFUSE));
    assert!(include_str!("../../../screen/viewer.html").contains(&format!("UAC_REFUSE = {UAC_REFUSE};")));
    let same = format!("UAC_REFUSE = 20, 21, 71, 125, 128, 129, {UAC_REFUSE}");
    // Por linhas: no Windows, o Git pode pôr-lhes outro fim.
    assert!(include_str!("../../../screen/native/link.py").lines().any(|line| line.ends_with(&same)));
}
