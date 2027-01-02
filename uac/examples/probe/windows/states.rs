//! `probe states`, como SYSTEM: por que estados passa o Windows durante um pedido. Este é o do passo 3, em que a
//! pessoa escreve a senha ou o PIN: não lê nenhuma tecla nem capta nenhuma imagem. O dos passos 1 e 2 é o `menu`.
use std::time::{Duration, Instant};

mod cover;
pub mod menu;
mod scene;

use super::Result;
use super::capture::prepare;
use super::report::line;
use scene::Scene;

/// A pessoa lê e carrega ao seu ritmo.
const WAIT: Duration = Duration::from_secs(180);
const LONGEST: Duration = Duration::from_secs(300);
/// Visto o bloqueio, sem pedidos durante isto, acabou.
const QUIET: Duration = Duration::from_secs(5);
/// Sem ter visto o bloqueio, a pessoa pode ainda ir repetir.
const PATIENCE: Duration = Duration::from_secs(180);

pub fn run() -> Result {
    let session = prepare()?;
    let mut scene = Scene::new(session, "passo 3");
    let (started, mut last, mut locked) = (Instant::now(), Instant::now(), false);
    loop {
        let now = scene.look();
        locked |= now.locked;
        if now.asking || !now.unlocked {
            last = Instant::now();
        }
        if scene.seen.is_empty() && started.elapsed() > WAIT {
            line("não apareceu nenhum pedido a tempo");
            break;
        }
        if started.elapsed() > LONGEST {
            line("passou o tempo todo: acaba aqui");
            break;
        }
        if !scene.seen.is_empty() && last.elapsed() > if locked { QUIET } else { PATIENCE } {
            break;
        }
        scene.rest();
    }
    line("fim");
    Ok(())
}
