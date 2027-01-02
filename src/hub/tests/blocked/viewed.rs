//! Um UAC visto e respondido dentro da projeção, de um agente ao outro; o ajudante é a fingir, mas as chaves, a cifra
//! e as regras são as verdadeiras.
use std::time::Instant;

use bindnet_uac::view::{Act, HELLO_SIZE, Look, Offer, Picture, Prompt, Reply, Stage, Talk, Watch, challenge};
use bindnet_uac::{Desktop, Identity, Key, Refused};

use super::unseen::{Shown, watching};
use super::*;
use crate::hub::uac::{AUTHORIZED, FORWARDED, keys};
use crate::wire::pane::{ready, window_key};

mod ends;
mod lock;
mod time;
mod window;

const ONE: Prompt = Prompt { process: 1, born: 2, window: 3 };

#[derive(Default)]
struct Screen(Vec<String>);

impl Stage for Screen {
    fn look(&mut self) -> Result<Option<Look>, Refused> {
        let bgra: Vec<u8> = (0..456 * 376u32).flat_map(|at| (at / 7).to_le_bytes()).collect();
        let desktop = Desktop { secure: true, consent: true, unlocked: true, ..Desktop::default() };
        let watch = Watch { desktop, focus: Some(ONE), covers: false, menu: false };
        Ok(Look::taken(&watch, Picture::captured(456, 376, &bgra).unwrap(), &watch))
    }

    fn local(&mut self) -> bool {
        false
    }

    fn act(&mut self, _: Prompt, act: &Act) -> bool {
        self.0.push(format!("{act:?}"));
        true
    }
}

struct Case {
    a: Computer,
    b: Computer,
    shown: Shown,
    helper: Identity,
    offer: Offer,
    challenge: Vec<u8>,
    dir: std::path::PathBuf,
}

async fn look<T: Send + 'static>(computer: &Computer, ask: impl FnOnce(&mut Hub) -> T + Send + 'static) -> T {
    let (send, receive) = tokio::sync::oneshot::channel();
    let _ = computer.events.send(Event::Look(Box::new(move |hub| _ = send.send(ask(hub)))));
    receive.await.unwrap()
}

/// O que o agente do Windows entregou ao ajudante; `None`: fechou o canal.
fn forwarded() -> Vec<Option<Vec<u8>>> {
    FORWARDED.with_borrow_mut(std::mem::take)
}

impl Case {
    async fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("bindnet-ver-uac-{name}-{}", std::process::id()));
        let (a, b, shown) = watching().await;
        let helper = Identity::generate().unwrap().0;
        let viewer = keys::identity(&dir, ID).unwrap().public();
        std::fs::write(dir.join("uac").join(format!("{ID}.pin")), helper.public()).unwrap();
        std::fs::write(dir.join("uac").join(format!("{ID}.word")), "girassol\n").unwrap();
        AUTHORIZED.with_borrow_mut(|keys| *keys = vec![viewer]);
        forwarded();
        let own = dir.clone();
        look(&a, move |hub| {
            hub.dir = own;
            hub.uac_replied(ID, &ready("outra"));
            assert!(hub.peers[ID].shelf_empty(), "uma página do navegador não sabe a chave");
            hub.uac_replied(ID, &ready(window_key()));
        })
        .await;
        look(&b, move |hub| {
            let trust = &mut hub.peers.get_mut(ID).unwrap().trust;
            trust.theirs = Some(viewer);
            trust.granted = bindnet_uac::Grant { view: true, far: true, ..Default::default() };
        })
        .await;
        let challenge = challenge().unwrap().to_vec();
        let offer = Offer::new(&helper, &challenge, vec![viewer], Instant::now()).unwrap();
        Self { a, b, shown, helper, offer, challenge, dir }
    }

    /// O ajudante abre o canal.
    async fn offered(&self) {
        self.b.input(Input::UacView(self.challenge.clone()));
        self.b.input(Input::UacView(self.offer.message().to_vec()));
        settle().await;
    }

    async fn sees(&self) -> bool {
        look(&self.a, |hub| hub.peers[ID].view.as_ref().is_some_and(|view| view.picture().is_some())).await
    }

    async fn joined(&mut self) -> Talk {
        self.offered().await;
        let answer = forwarded().pop().flatten().expect("devia responder à oferta");
        Talk::new(self.offer.accept(&answer, Instant::now()).unwrap().1)
    }

    /// O ajudante manda o que tem e ouve o que chegou.
    async fn turn(&self, talk: &mut Talk, screen: &mut Screen) {
        while let Some(message) = talk.next(Instant::now(), screen).unwrap() {
            self.b.input(Input::UacView(message));
        }
        settle().await;
        for message in forwarded().into_iter().flatten() {
            assert_eq!(talk.hear(&message, Instant::now(), screen), Ok(true));
        }
    }

    async fn say(&self, reply: Reply) {
        look(&self.a, move |hub| hub.peers.get_mut(ID).unwrap().reply_view(reply)).await;
        settle().await;
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[tokio::test]
async fn it_is_seen_and_answered_from_the_other_computer() {
    let mut case = Case::new("certo").await;
    let (mut talk, mut screen) = (case.joined().await, Screen::default());
    case.turn(&mut talk, &mut screen).await;
    assert!(case.sees().await, "a imagem chegou inteira");
    case.say(Reply::Shown(1)).await;
    case.say(Reply::Arm(1)).await;
    for _ in 0..10 {
        sleep(Duration::from_millis(100)).await;
        case.turn(&mut talk, &mut screen).await;
    }
    case.say(Reply::Press(1, Key::Escape)).await;
    case.turn(&mut talk, &mut screen).await;
    assert_eq!(screen.0, ["Press(Escape)"]);
    case.b.input(Input::UacView(talk.end(Instant::now()).unwrap()));
    settle().await;
    assert!(!case.sees().await, "o pedido saiu: a imagem larga-se");
}
