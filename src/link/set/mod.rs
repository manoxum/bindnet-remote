use std::sync::{Arc, Mutex};

use tokio::time::Instant;

use super::Link;
use super::direct::introduces;
use super::media::{Rules, Session};
use crate::wire::frames::{self, BUTTON, ENTER, HELLO, KEY, LEAVE, MOTION, POINTER, SCROLL, TEXT, UAC_GESTURE};

mod choice;
mod confirm;
mod heavy;
mod inlet;
mod state;
mod switch;
#[cfg(test)]
mod tests;
mod trial;

use state::State;

/// Os canais até um nó e para que serve cada um.
pub struct Set {
    issuer: bool,
    pub(super) state: Mutex<State>,
}

impl Set {
    pub fn new(issuer: bool) -> Arc<Set> {
        Arc::new(Set { issuer, state: Mutex::default() })
    }

    /// O que se aceita aqui; o que está aberto por outro meio fecha já.
    pub fn accept(&self, mine: Rules) {
        let mut state = self.state.lock().unwrap();
        state.mine = mine;
        state.links.iter().filter(|link| !mine.opens(link.medium.kind)).for_each(|link| link.close());
        state.restrain();
    }

    /// Meios que os dois aceitam.
    pub fn agreed(&self) -> Rules {
        self.state.lock().unwrap().agreed()
    }

    /// Uma mensagem que chegou por este meio pode valer?
    pub fn admits(&self, kind: u8, data: &[u8], medium: &str) -> bool {
        let mine = self.state.lock().unwrap().mine;
        // O gateway que só serve para apresentar não leva mais nada.
        if medium == "gateway" && !mine.either().has(medium) {
            return mine.opens(medium) && introduces(kind);
        }
        Session::of(kind, data).map_or(mine.either(), |session| mine.of(session)).has(medium)
    }

    /// Junta um canal, se o meio dele se aceita aqui. No mesmo caminho fica só um: os dois lados escolhem o que foi ligado
    /// por quem emitiu o emparelhamento, para não fecharem ambos.
    pub fn add(&self, link: Arc<Link>) -> bool {
        let mut state = self.state.lock().unwrap();
        if !state.mine.opens(link.medium.kind) {
            return false;
        }
        state.links.retain(|other| other.alive());
        if let Some(at) = state.links.iter().position(|other| other.path == link.path) {
            // Primeiro a versão mais nova do aperto de mão.
            let rank = |link: &Link| (!link.is_old(), link.dialed == self.issuer);
            if rank(&state.links[at]) > rank(&link) {
                return false;
            }
            state.links.remove(at).close();
        }
        state.links.push(link);
        state.restrain();
        true
    }

    /// Já há um canal por UDP ao lado deste?
    pub fn has_udp(&self, tcp: &Link) -> bool {
        self.state.lock().unwrap().links.iter().any(|link| link.udp && link.alive() && link.path == format!("{}|udp", tcp.path))
    }

    /// Os canais que servem a alguma das sessões, o melhor primeiro.
    pub fn links(&self) -> Vec<Arc<Link>> {
        self.state.lock().unwrap().sorted()
    }

    #[cfg(test)]
    pub fn close_medium(&self, kind: &str) {
        self.state.lock().unwrap().links.iter().filter(|link| link.medium.kind == kind).for_each(|link| link.close());
    }

    pub fn close(&self) {
        self.state.lock().unwrap().links.drain(..).for_each(|link| link.close());
    }

    /// Envia pelo canal da sessão a que a mensagem pertence; `false` se não há nenhum.
    pub fn send(&self, kind: u8, data: Vec<u8>) -> bool {
        let mut state = self.state.lock().unwrap();
        let link = match Session::of(kind, &data) {
            Some(session) => state.choose(session),
            // A apresentação passa sempre: é ela que diz ao outro o que se aceita.
            None if kind == HELLO => state.alive().into_iter().next(),
            None => state.choose(Session::Control).or_else(|| state.choose(Session::Display)),
        };
        let Some(link) = link else { return state.unsent(kind, &data) };
        match kind {
            KEY | BUTTON => {
                match frames::read_code(&data) {
                    Some((code, true)) => drop(state.held.insert(code)),
                    Some((code, false)) => drop(state.held.remove(&code)),
                    None => return false,
                }
                state.last_use = Some(Instant::now());
            }
            LEAVE => state.held.clear(),
            MOTION | POINTER | SCROLL | ENTER | TEXT | UAC_GESTURE => state.last_use = Some(Instant::now()),
            _ => {}
        }
        link.send(kind, data);
        true
    }

    /// Uma vez por segundo. Onde não cabem dois, o da versão antiga fecha-se quando ninguém o usa, e volta já na nova.
    pub fn tend(&self) {
        let mut state = self.state.lock().unwrap();
        state.compare();
        state.park();
        if !state.busy() {
            state.links.iter().filter(|link| link.outgrown() && matches!(link.medium.kind, "bluetooth" | "gateway")).for_each(|link| link.close());
        }
    }

    pub fn busy(&self) -> bool {
        self.state.lock().unwrap().busy()
    }

    /// Chegou controle do outro lado.
    pub fn used(&self) {
        self.state.lock().unwrap().last_use = Some(Instant::now());
    }

    /// Há imagem a passar.
    pub fn watch(&self, on: bool) {
        self.state.lock().unwrap().watching = on;
    }

    /// Canal desta sessão agora.
    pub fn of(&self, session: Session) -> Option<Arc<Link>> {
        self.state.lock().unwrap().choose(session)
    }
}
