//! O visor próprio de uma janela solta, sem navegador: GTK 4 com a imagem descodificada pela placa
//! (VA-API). Vai dentro do agente e corre no Python do sistema, sem deixar ficheiros no disco. Sem o
//! que precisa, sai logo e quem o chamou abre o navegador com o mesmo endereço.
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::time::Instant;

use crate::wire::pane::{WINDOW_KEY, window_key};

#[cfg(test)]
mod tests;

const SCRIPT: &str = concat!(
    include_str!("link.py"),
    include_str!("input.py"),
    include_str!("icon.py"),
    "STYLE = \"\"\"",
    include_str!("dock/style.css"),
    "\"\"\"\n",
    include_str!("dock/orb.py"),
    include_str!("dock/dock.py"),
    include_str!("ask/still.py"),
    include_str!("ask/hand.py"),
    include_str!("ask/ask.py"),
    include_str!("ask/words.py"),
    include_str!("ask/sheet.py"),
    include_str!("ask/asking.py"),
    include_str!("bolt/latch.py"),
    include_str!("bolt/words.py"),
    include_str!("bolt/face.py"),
    include_str!("bolt/bolting.py"),
    include_str!("dock/wall.py"),
    include_str!("dock/notes.py"),
    include_str!("shape.py"),
    include_str!("pin.py"),
    include_str!("window.py")
);
/// O Python da distribuição é o que tem as ligações ao GTK.
const PYTHON: &str = "/usr/bin/python3";
/// Falhar neste tempo é não ter chegado a abrir: o endereço ainda serve.
const SETTLED: Duration = Duration::from_secs(5);

/// `false`: nem arrancou. Se desistir logo a seguir, chama `instead` com o mesmo endereço.
pub fn open(address: &str, instead: fn(&str)) -> bool {
    let mut program = Command::new(PYTHON);
    // O endereço leva o segredo da janela: no ambiente, e não nos argumentos que o `ps` mostra.
    program.args(["-I", "-c", SCRIPT]).env("BINDNET_VIEWER", address).env(WINDOW_KEY, window_key()).stdin(Stdio::null()).stdout(Stdio::null());
    let Ok(mut child) = program.spawn() else { return false };
    let (address, started) = (address.to_string(), Instant::now());
    tokio::spawn(async move {
        let ended = child.wait().await;
        if started.elapsed() < SETTLED && !ended.is_ok_and(|status| status.success()) {
            instead(&address);
        }
    });
    true
}
