//! A placa «Bindnet»: uma saída de som que toca em várias ao mesmo tempo. Quem distribui é o servidor de som, no
//! próprio grafo: o som não passa por este programa nem ganha atraso com cada destino.
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::time::sleep;

use super::outputs::pactl;
use crate::phone::adb::command;

pub const NAME: &str = "bindnet.sound";
const RETRY: Duration = Duration::from_secs(3);

/// Acaba com o programa que o lançou, mesmo que este morra de repente: a entrada fecha-se.
const KEEPER: &str = r#"pipewire -c "$0" & cat > /dev/null; kill $!"#;

/// Mantém a placa na lista do sistema até o futuro ser largado.
pub async fn keep(dir: PathBuf, targets: Vec<String>) {
    run(dir.join("sound-group.conf"), config(&targets)).await
}

pub(super) async fn run(file: PathBuf, text: String) {
    if let Err(problem) = tokio::fs::write(&file, text).await {
        return eprintln!("som: {problem}");
    }
    loop {
        let mut keeper = command("sh");
        keeper.args(["-c", KEEPER]).arg(&file).stdin(Stdio::piped()).stdout(Stdio::null()).kill_on_drop(false);
        match keeper.spawn() {
            Ok(mut running) => {
                let open = running.stdin.take();
                let _ = running.wait().await;
                drop(open);
            }
            Err(problem) => return eprintln!("som: {problem}"),
        }
        sleep(RETRY).await;
    }
}

/// O som do computador passa a sair por `output`; a placa acabada de abrir pode ainda não estar na lista.
pub async fn choose(output: String) {
    for _ in 0..20 {
        sleep(Duration::from_millis(150)).await;
        if pactl(&["set-default-sink", &output]).status().await.is_ok_and(|status| status.success()) {
            return;
        }
    }
}

/// Só nomes simples entram na configuração do servidor de som; o painel já os confere.
pub(super) fn plain(name: &&String) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c))
}

/// O que um programa pequeno do servidor de som precisa; `module` é o que ele faz.
pub(super) fn program(module: &str) -> String {
    format!(
        r#"context.properties = {{ log.level = 1 }}
context.spa-libs = {{ audio.convert.* = audioconvert/libspa-audioconvert support.* = support/libspa-support }}
context.modules = [
  {{ name = libpipewire-module-rt args = {{ nice.level = -11 }} flags = [ ifexists nofail ] }}
  {{ name = libpipewire-module-protocol-native }}
  {{ name = libpipewire-module-client-node }}
  {{ name = libpipewire-module-adapter }}
  {module}
]
"#
    )
}

fn config(targets: &[String]) -> String {
    let rules: String = targets.iter().filter(plain).map(|name| format!("{{ media.class = \"Audio/Sink\" node.name = \"{name}\" }} ")).collect();
    program(&format!(
        r#"{{ name = libpipewire-module-combine-stream args = {{
    combine.mode = sink
    node.name = "{NAME}"
    node.description = "Bindnet"
    combine.latency-compensate = false
    combine.props = {{ audio.position = [ FL FR ] priority.session = 1 node.latency = 240/48000 }}
    stream.props = {{ stream.dont-remix = true node.latency = 240/48000 }}
    stream.rules = [ {{ matches = [ {rules}] actions = {{ create-stream = {{ }} }} }} ]
  }} }}"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_cannot_add_configuration() {
        let text = config(&["alsa_output.pci-0000:x".into(), "x\" } ] } ; y".into(), String::new()]);
        assert!(text.contains(r#"node.name = "alsa_output.pci-0000:x""#) && !text.contains("; y"));
        assert_eq!(text.matches("media.class").count(), 1);
    }
}
