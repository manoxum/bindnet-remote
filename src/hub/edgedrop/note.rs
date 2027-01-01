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
#[derive(Default)]
struct Trace {
    number: u64,
    now: Option<(Instant, Instant)>,
}

static TRACE: Mutex<Trace> = Mutex::new(Trace { number: 0, now: None });

pub(super) fn note(why: &str) {
    let stamp = TRACE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).stamp(Instant::now());
    note_as("atravessar ficheiros", &format!("{stamp} {why}"));
}

/// Começa outra travessia: sem isto, tentar de novo em menos de 15 s continuava o número da anterior.
pub(super) fn fresh() {
    TRACE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).now = None;
}

impl Trace {
    fn stamp(&mut self, at: Instant) -> String {
        let start = match self.now {
            Some((start, last)) if at.saturating_duration_since(last) < QUIET => start,
            _ => {
                self.number += 1;
                at
            }
        };
        self.now = Some((start, at));
        format!("[#{} +{} ms]", self.number, at.saturating_duration_since(start).as_millis())
    }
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
        let (start, mut trace) = (Instant::now(), Trace::default());
        assert_eq!(trace.stamp(start), "[#1 +0 ms]");
        assert_eq!(trace.stamp(start + Duration::from_millis(40)), "[#1 +40 ms]");
        assert_eq!(trace.stamp(start + QUIET * 2), "[#2 +0 ms]");
        trace.now = None;
        assert_eq!(trace.stamp(start + QUIET * 2), "[#3 +0 ms]", "outra tentativa logo a seguir");
    }
}
