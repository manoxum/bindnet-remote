//! Desbloquear com o PIN a partir da janela de quem controla. O ajudante é a fingir, com as chaves e as regras verdadeiras.
use bindnet_uac::lock::{ASK_SIZE, Attempts, Heard, Outcome, REQUEST_SIZE, Ready};

use super::*;
use crate::hub::uac::{ASKED, NEAR};
use crate::wire::bolt::Told;
use crate::wire::frames::{UNLOCK_SEEN, UNLOCK_TOLD};

mod limits;

const OPEN: &[u8] = &[1];
const PIN: &[u8] = b"\x022580";

struct Lock(Case, Attempts);

impl Lock {
    async fn new(name: &str) -> Self {
        let case = Case::new(&format!("pin-{name}")).await;
        ASKED.take();
        NEAR.set(true);
        let mut lock = Self(case, Attempts::default());
        lock.told();
        lock
    }

    async fn says(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        let data = data.to_vec();
        look(&self.0.a, move |hub| hub.unlock_said(ID, data)).await;
        settle().await;
        self.told()
    }

    fn told(&mut self) -> Vec<Vec<u8>> {
        let mut found = vec![];
        while let Ok(message) = self.0.shown.try_recv() {
            let data = message.into_data();
            // Repete se se pode, a cada aviso.
            if data[0] == UNLOCK_SEEN && data[1] != 0 {
                found.push(data[1..].to_vec());
            }
        }
        found
    }

    async fn answers(&mut self, data: Vec<u8>) -> Vec<Vec<u8>> {
        // Pelo caminho todo: do ajudante ao agente do Windows, e dele a quem controla.
        self.0.b.input(Input::Unlock(Heard::Answer(data)));
        settle().await;
        self.told()
    }

    /// A resposta ao que se pediu chega quando já ninguém a espera.
    async fn late(&mut self) {
        assert_eq!(ASKED.take().len(), 1);
        assert!(self.answers(vec![]).await.is_empty());
    }

    /// O ajudante fecha o canal sem responder ao que tinha, e abre outro.
    async fn shuts(&mut self) {
        self.0.b.input(Input::Unlock(Heard::Closed));
        self.0.b.input(Input::Unlock(Heard::Open));
        settle().await;
        ASKED.take();
        assert!(self.told().is_empty());
    }

    /// Um agente do Windows que manda o que quer, sem o ajudante.
    async fn lies(&mut self, data: Vec<u8>) -> Vec<Vec<u8>> {
        look(&self.0.b, move |hub| hub.peers[ID].links.send(UNLOCK_TOLD, data)).await;
        settle().await;
        self.told()
    }

    async fn ready(&self) -> Ready {
        let asked = ASKED.take();
        assert_eq!(asked.iter().map(Vec::len).collect::<Vec<_>>(), [REQUEST_SIZE]);
        let viewer = keys::identity(&self.0.dir, ID).unwrap().public();
        Ready::new(&self.0.helper, vec![viewer], self.1, &asked[0], Instant::now()).unwrap()
    }

    /// Carrega no orbe e fica a escrever.
    async fn opens(&mut self) {
        assert_eq!(self.says(OPEN).await, Vec::<Vec<u8>>::new());
        let offer = self.ready().await.message().to_vec();
        assert_eq!(self.answers(offer).await, [Told::Confirmed(self.1.left(), "girassol".into()).write()]);
    }

    /// Escreve o PIN, e o ajudante responde.
    async fn types(&mut self, outcome: Outcome) -> Vec<Vec<u8>> {
        assert!(self.says(PIN).await.is_empty());
        let mut ready = self.ready().await;
        assert!(self.answers(ready.message().to_vec()).await.is_empty());
        let asked = ASKED.take();
        assert_eq!(asked.iter().map(Vec::len).collect::<Vec<_>>(), [ASK_SIZE]);
        let (_, pin, mut answer) = ready.accept(&asked[0], &mut self.1, Instant::now()).unwrap();
        assert_eq!(pin.digits(), &PIN[1..]);
        if outcome == Outcome::Untried {
            assert!(answer.give_back(&mut self.1));
        }
        self.answers(answer.say(outcome).unwrap()).await
    }
}

#[tokio::test]
async fn a_pin_opens_it_and_a_wrong_one_says_how_many_are_left() {
    let mut lock = Lock::new("certo").await;
    lock.opens().await;
    assert_eq!(lock.types(Outcome::Wrong).await, [Told::Wrong(2).write()]);
    assert_eq!(lock.types(Outcome::Opened).await, [Told::Opened.write()]);
    assert_eq!(lock.says(PIN).await, [Told::Silent.write()]);
    assert!(ASKED.take().is_empty(), "aberto, não sai mais nenhum PIN");
}

#[tokio::test]
async fn the_last_one_says_there_are_no_more() {
    let mut lock = Lock::new("gasto").await;
    lock.opens().await;
    for left in [2, 1] {
        assert_eq!(lock.types(Outcome::Wrong).await, [Told::Wrong(left).write()]);
    }
    assert_eq!(lock.types(Outcome::Wrong).await, [Told::Spent.write()]);
    lock.says(OPEN).await;
    let offer = lock.ready().await.message().to_vec();
    assert_eq!(lock.answers(offer).await, [Told::Spent.write()]);
}

#[tokio::test]
async fn one_that_was_not_tried_does_not_count() {
    let mut lock = Lock::new("devolvido").await;
    lock.opens().await;
    assert!(lock.types(Outcome::Untried).await.is_empty(), "é outra oferta que diz quantas restam");
    let offer = lock.ready().await.message().to_vec();
    assert_eq!(lock.answers(offer).await, [Told::Untried(3).write()]);
    assert_eq!(lock.types(Outcome::Opened).await, [Told::Opened.write()]);
}
