//! No Linux os avisos vêm do XFixes, por um programa curto do Python do sistema (sem dependências
//! novas no agente). Sem XWayland ou sem Python fica como antes: só à borda e no foco da janela.
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::mpsc::UnboundedSender;

const SCRIPT: &str = include_str!("selection.py");

/// Arranca o vigia; a primeira linha diz que já está a ouvir.
fn start(display: Option<&str>) -> Option<(Child, Lines<BufReader<ChildStdout>>)> {
    let mut program = Command::new("/usr/bin/python3");
    if let Some(display) = display {
        program.env("DISPLAY", display);
    }
    program.args(["-I", "-c", SCRIPT]).stdin(Stdio::null()).stdout(Stdio::piped()).kill_on_drop(true);
    let mut child = program.spawn().ok()?;
    let lines = BufReader::new(child.stdout.take()?).lines();
    Some((child, lines))
}

pub(super) async fn run(changed: UnboundedSender<()>) {
    // Um XWayland que reinicie volta a ser vigiado; sem ele, não se insiste para sempre.
    let mut failures = 0;
    while failures < 5 {
        failures += 1;
        let Some((mut child, mut lines)) = start(None) else { break };
        while let Ok(Some(line)) = lines.next_line().await {
            if line == "pronto" {
                failures = 0;
            }
            if line == "mudou" && changed.send(()).is_err() {
                return;
            }
        }
        let _ = child.wait().await;
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
    eprintln!("área de transferência: as capturas de ecrã só seguem à borda e ao mudar de janela (sem vigia do XWayland)");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Num servidor X só para o ensaio (Xvfb): a área de transferência da pessoa não é tocada.
    #[tokio::test]
    #[ignore = "precisa de BINDNET_TEST_DISPLAY com um Xvfb à parte"]
    async fn each_new_copy_is_told() {
        let display = std::env::var("BINDNET_TEST_DISPLAY").expect("um Xvfb à parte");
        assert_ne!(Some(&display), std::env::var("DISPLAY").ok().as_ref(), "nunca o ecrã da pessoa");
        let (_child, mut lines) = start(Some(&display)).unwrap();
        let next = async |lines: &mut Lines<BufReader<ChildStdout>>| tokio::time::timeout(Duration::from_secs(5), lines.next_line()).await;
        assert_eq!(next(&mut lines).await.unwrap().unwrap().as_deref(), Some("pronto"));
        for _ in 0..2 {
            let mut copy = Command::new("sh");
            copy.args(["-c", "printf ensaio | xclip -selection clipboard -i >/dev/null 2>&1"]).env("DISPLAY", &display);
            assert!(copy.status().await.unwrap().success());
            assert_eq!(next(&mut lines).await.unwrap().unwrap().as_deref(), Some("mudou"));
        }
    }
}
