//! O rato é de quem mexe no seu. Com um só a controlar, quem está sentado manda o ponteiro dele
//! para casa; com vários, fica a regra de sempre: a pessoa passa à frente e eles esperam.
use std::collections::BTreeSet;

use tokio::time::{Duration, Instant};

use crate::hub::{Hub, Peer};
use crate::input::Watching;
use crate::wire::frames::{ENTER, HELD, POINTER, SENT_HOME};

const AGAIN: Duration = Duration::from_millis(500);

/// Mandado para casa e ainda não voltou a entrar. Se continua a mandar gestos, o aviso perdeu-se
/// numa troca de canal: repete-se.
pub(super) fn still_home(peer: &mut Peer, kind: u8, now: Instant) -> bool {
    let Some(told) = peer.sent_home.filter(|_| kind != ENTER) else { return false };
    if kind != HELD && now >= told + AGAIN {
        peer.sent_home = Some(now);
        peer.links.send(SENT_HOME, vec![]);
    }
    true
}

/// Se desenha ele próprio os cursores. Com o rato dele sobre a imagem, esta deixa de o levar.
pub(super) fn draws(peer: &Peer, kind: u8) -> bool {
    let draws = peer.draws_cursors();
    if draws && kind == POINTER {
        #[cfg(windows)]
        crate::screen::win::steered_by_viewer();
    }
    draws
}

impl Hub {
    pub(super) fn watching(&self, now: Instant) -> Watching {
        match () {
            _ if self.room.arbiter.crowded(now) => Watching::Many,
            _ if self.peers.values().any(Peer::yields_to_person) => Watching::One,
            _ => Watching::Nobody,
        }
    }

    /// Diz se havia quem mandar para casa.
    pub(in crate::hub) fn send_home(&mut self) -> bool {
        // Com vários, a pessoa passa à frente e eles esperam.
        !self.room.arbiter.crowded(Instant::now()) && self.send_home_but(&BTreeSet::new(), "alguém mexe neste computador")
    }

    /// O mesmo, mesmo com vários, deixando ficar quem consegue mexer apesar do que está à frente.
    pub(in crate::hub) fn send_home_but(&mut self, stay: &BTreeSet<String>, why: &str) -> bool {
        let inside: Vec<String> = self.peers.iter().filter(|(id, peer)| peer.yields_to_person() && !stay.contains(*id)).map(|(id, _)| id.clone()).collect();
        for id in &inside {
            let Some(peer) = self.peers.get_mut(id) else { continue };
            eprintln!("ponteiro de {} mandado para casa: {why}", peer.node.name);
            peer.links.send(SENT_HOME, vec![]);
            (peer.sent_home, peer.entered, peer.last_gesture) = (Some(Instant::now()), false, None);
            self.uac_left(id);
            self.leave_room(id);
        }
        self.pilot.suspend(self.peers.values().any(Peer::is_steering_me));
        !inside.is_empty()
    }
}
