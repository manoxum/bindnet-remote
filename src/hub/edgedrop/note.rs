//! Porque é que uma travessia de ficheiros não aconteceu: uma linha por acontecimento no registo do
//! agente, só com textos fixos, nunca nomes, caminhos nem conteúdo. Nada disto corre nos ganchos.
//! Cada linha leva o número da travessia e os ms desde a primeira: sem isso, no registo, duas
//! tentativas seguidas não se distinguem nem se vê onde o tempo se gastou.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::appwindow::log::note_as;
use crate::hub::Hub;

/// Sem linhas durante isto, a seguinte já é de outra travessia.
const QUIET: Duration = Duration::from_secs(15);

/// A travessia em curso: o número, quando começou e a última linha.
static TRACE: Mutex<Option<(u64, Instant, Instant)>> = Mutex::new(None);

pub(super) fn note(why: &str) {
    note_as("atravessar ficheiros", &format!("{} {why}", stamp(Instant::now())));
}

fn stamp(now: Instant) -> String {
    let mut trace = TRACE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (number, start) = match *trace {
        Some((number, start, last)) if now.saturating_duration_since(last) < QUIET => (number, start),
        Some((number, ..)) => (number + 1, now),
        None => (1, now),
    };
    *trace = Some((number, start, now));
    format!("[#{number} +{} ms]", now.saturating_duration_since(start).as_millis())
}

impl Hub {
    /// O que impede uma referência do nó de cair aqui. `local`: é o rato daqui que a leva, e então
    /// não se mexe neste computador por fora: não precisa da permissão do sistema nem de lugar.
    pub(super) fn land_refusal(&self, node: &str, local: bool) -> Option<&'static str> {
        let Some(peer) = self.peers.get(node) else { return Some("o nó já não está ligado") };
        match () {
            _ if !peer.node.clipboard_files => Some("«Copiar e colar ficheiros» está desligado cá para esse nó"),
            _ if peer.node.mobile => Some("um celular não atravessa ficheiros"),
            _ if local => None,
            _ if !self.ready => Some("o sistema ainda não deu a permissão para mexer neste computador"),
            _ if !self.admits(node) => Some("já cá está o máximo de pessoas"),
            _ if self.room.crowded() => Some("há mais de uma pessoa a controlar"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_gap_starts_another_crossing() {
        let start = Instant::now();
        let first = stamp(start);
        let number: u64 = first[2..first.find(' ').unwrap()].parse().unwrap();
        assert_eq!(stamp(start + Duration::from_millis(40)), format!("[#{number} +40 ms]"));
        assert_eq!(stamp(start + QUIET * 2), format!("[#{} +0 ms]", number + 1));
    }
}
