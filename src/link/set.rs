use std::sync::{Arc, Mutex};

use tokio::time::Instant;

use super::Link;
use super::direct::introduces;
use super::media::{Rules, Session};
use super::route::{self, Route};
use super::state::State;
use crate::wire::frames::{self, BUTTON, ENTER, HELLO, KEY, LEAVE, MOTION, POINTER, SCROLL, TEXT};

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
            let preferred = |link: &Link| link.dialed == self.issuer;
            if preferred(&state.links[at]) && !preferred(&link) {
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
        let Some(link) = link else { return false };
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
            MOTION | POINTER | SCROLL | ENTER | TEXT => state.last_use = Some(Instant::now()),
            _ => {}
        }
        link.send(kind, data);
        true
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

    /// Por onde podem ir blocos de ficheiro, todos ao mesmo tempo, o melhor primeiro. Com o
    /// controle em uso, fica-lhe o seu meio; só sem outro é que os ficheiros o partilham.
    pub fn bulk(&self) -> Vec<Route> {
        let taken = self.taken();
        self.spare(taken.as_deref())
    }

    /// Meio que o controle ou a imagem está a usar agora.
    pub fn taken(&self) -> Option<String> {
        let mut state = self.state.lock().unwrap();
        let session = if state.watching { Session::Display } else { Session::Control };
        state.busy().then(|| state.choose(session).or_else(|| state.choose(Session::Control))).flatten().map(|link| link.medium.name.clone())
    }

    /// O mesmo para os serviços, que também dão a vez ao som sem imagem nem gestos.
    pub fn taken_or_playing(&self) -> Option<String> {
        self.taken().or_else(|| self.links().into_iter().find(|link| link.playing()).map(|link| link.medium.name.clone()))
    }

    /// Canais para dados pesados, a deixar livre o meio `taken`.
    pub fn spare(&self, taken: Option<&str>) -> Vec<Route> {
        route::spare(self.links(), taken)
    }
}
