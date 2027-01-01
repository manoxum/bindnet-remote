//! Agente de controle remoto do Bindnet. É lançado pelo programa de computador, que lhe dá os
//! acordos válidos pela entrada e lê o estado pela saída. Ver docs/SoT/remote-control.md.
mod appwindow;
mod bulk;
mod clipboard;
#[cfg(windows)]
mod crash;
mod devices;
mod direct;
mod dragout;
mod dropzone;
mod files;
#[cfg(windows)]
mod handover;
mod hub;
mod input;
mod ipc;
mod link;
mod net;
mod phone;
mod preview;
mod screen;
mod sound;
mod tunnel;
mod udp;
mod wire;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc::unbounded_channel;

use hub::{Event, Hub};
use ipc::Ask;

// Um só fio: nada espera por trancas, e a memória fica pequena.
#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    #[cfg(windows)]
    crash::watch();
    // A janela de «Projetar neste monitor» é este mesmo programa, noutro processo.
    #[cfg(windows)]
    if let Some(done) = screen::projection_window() {
        return done;
    }
    // O ensaio do arrasto corre sozinho, sem acordos nem ligações.
    if let Some(done) = dragout::command() {
        return done;
    }
    tokio::task::LocalSet::new().run_until(serve()).await
}

async fn serve() -> anyhow::Result<()> {
    // Antes de qualquer pedido ao sistema: o GNOME guarda as permissões por aplicação, e sem
    // um nome fixo voltava a perguntar conforme a forma como o programa foi aberto.
    #[cfg(target_os = "linux")]
    input::identify().await;
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    // Sem configuração não há nada a fazer.
    let first = loop {
        match lines.next_line().await?.as_deref().map(serde_json::from_str) {
            Some(Ok(Ask::Config(config))) => break config,
            Some(_) => {}
            None => return Ok(()),
        }
    };
    step("configuração recebida");
    #[cfg(windows)]
    handover::take_over().await;
    bindnet_p2p::home::start();
    let (events, waiting) = unbounded_channel();
    let hub = Hub::start(first, events.clone()).await?;
    step("centro pronto");
    let read = async {
        while let Ok(Some(line)) = lines.next_line().await {
            match serde_json::from_str(&line) {
                Ok(ask) => drop(events.send(Event::Ask(ask))),
                Err(problem) => eprintln!("pedido inválido: {problem}"),
            }
        }
        #[cfg(windows)]
        handover::stay().await;
    };
    tokio::select! { _ = hub.run(waiting) => {}, _ = read => {} }
    Ok(())
}

/// Marcos do arranque no registo: se o agente cair, sabe-se até onde chegou.
fn step(reached: &str) {
    eprintln!("arranque: {reached}");
}
