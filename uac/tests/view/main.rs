//! O agente é o adversário: vê tudo o que passa e pode guardar, trocar, repetir ou cortar.
mod answer;
mod conversation;
mod hello;
mod pace;
mod picture;
mod settle;
mod talk;
mod target;
mod whole;

use std::time::{Duration, Instant};

use bindnet_uac::view::*;
use bindnet_uac::*;

struct Case {
    helper: Identity,
    controller: Identity,
    challenge: Vec<u8>,
    offer: Offer,
    now: Instant,
}

fn key() -> Identity {
    Identity::generate().unwrap().0
}

fn case() -> Case {
    let (helper, controller, now) = (key(), key(), Instant::now());
    let (_, challenge) = Helper::start(Mode::Prompt, vec![], now).unwrap();
    let offer = Offer::new(&helper, &challenge, vec![controller.public()], now).unwrap();
    Case { helper, controller, challenge, offer, now }
}

impl Case {
    fn view(&self, offer: &[u8]) -> Result<(Vec<u8>, Channel), Refused> {
        view(&self.controller, &self.helper.public(), &self.challenge, offer, self.now)
    }

    /// A conversa dos dois lados: o ajudante e quem vê.
    fn joined(&mut self) -> (Channel, Channel) {
        let (answer, viewer) = self.view(self.offer.message()).unwrap();
        let (who, helper) = self.offer.accept(&answer, self.now).unwrap();
        assert_eq!(who, self.controller.public());
        (helper, viewer)
    }
}

fn refusal<T>(result: Result<T, Refused>) -> Refused {
    result.err().expect("devia recusar")
}
