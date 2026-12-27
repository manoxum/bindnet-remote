//! Com a ligação feita: medir os outros caminhos e mudar quando este se cala.
use std::sync::Weak;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::time::{Instant, sleep};

use super::Gate;
use super::quiet::patience;

/// Entre voltas, com a ligação feita: em uso, parada (a tempo de os routers não se esquecerem dos
/// outros caminhos).
const BUSY: Duration = Duration::from_secs(1);
const IDLE: Duration = Duration::from_secs(10);
/// Pacotes por segundo a partir dos quais a ligação está em uso.
const USED: usize = 10;

/// Com a ligação feita, continua a medir os outros caminhos. Acaba quando ninguém usa a porta.
pub(super) async fn watch(gate: Weak<Gate>) {
    let (mut since, mut answered) = (Instant::now(), true);
    loop {
        let Some(open) = gate.upgrade() else { return };
        let (doubt, choice, wait) = {
            let mut ways = open.ways.lock().unwrap();
            let (choice, round) = (ways.choice(), ways.round());
            // Uma volta interrompida não conta: as respostas ainda vêm a caminho.
            let undecided = answered && ways.review();
            (undecided || choice && ways.quiet.lasts(round), choice, patience(round))
        };
        let used = open.arrived.swap(0, Ordering::Relaxed) as f64 > USED as f64 * since.elapsed().as_secs_f64();
        since = Instant::now();
        open.knock();
        let silence = open.silence.clone();
        drop(open);
        answered = if doubt {
            sleep(wait).await;
            true
        } else {
            tokio::select! {
                _ = silence.notified() => false,
                _ = sleep(if used && choice { BUSY } else { IDLE }) => true,
            }
        };
    }
}
