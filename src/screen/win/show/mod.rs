//! A janela de «Projetar neste monitor»: sem moldura, a ocupar o monitor escolhido, com a imagem da placa
//! gráfica direta ao ecrã, como um jogo. Corre noutro processo deste executável: uma falha da placa leva
//! só a janela, e não o controle. Se não conseguir abrir, quem a chamou abre o navegador.
mod frame;
mod image;
mod input;
mod link;
#[cfg(test)]
mod measure;
mod notes;
mod pin;
mod reading;
mod sound;
#[cfg(test)]
mod tests;
mod window;

use crate::wire::pane;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::time::Instant;

use crate::phone::adb::command;
use link::Target;

const ARGUMENT: &str = "projection-window";
/// O endereço leva o segredo da janela: no ambiente, e não na linha de comandos, que se vê de fora.
const ADDRESS: &str = "BINDNET_VIEWER";
/// Falhar neste tempo é não ter chegado a abrir: o endereço ainda serve.
const SETTLED: Duration = Duration::from_secs(5);

/// `false`: nem arrancou. Se desistir logo a seguir, chama `instead` com o mesmo endereço.
pub fn open(address: &str, instead: fn(&str)) -> bool {
    let Ok(own) = std::env::current_exe() else { return false };
    let mut window = command(own);
    window.arg(ARGUMENT).env(ADDRESS, address).env(pane::WINDOW_KEY, pane::window_key()).stdout(Stdio::null()).stderr(Stdio::inherit()).kill_on_drop(false);
    let spawned = window.spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(problem) => {
            eprintln!("visor: a janela da projeção não arrancou: {problem}");
            return false;
        }
    };
    let (address, started) = (address.to_string(), Instant::now());
    tokio::spawn(async move {
        let ended = child.wait().await;
        if !ended.as_ref().is_ok_and(|status| status.success()) {
            eprintln!("visor: a janela da projeção falhou ({ended:?})");
            if started.elapsed() < SETTLED {
                instead(&address);
            }
        }
    });
    true
}

/// O processo da janela, se foi para isso que este executável foi chamado.
pub fn run_if_asked() -> Option<Result<()>> {
    if std::env::args().nth(1).as_deref() != Some(ARGUMENT) {
        return None;
    }
    Some(run())
}

fn run() -> Result<()> {
    let address = std::env::var(ADDRESS).context("falta o endereço da janela")?;
    let target = Target::parse(&address).context("endereço da janela inválido")?;
    window::run(target)
}
