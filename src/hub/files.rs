use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::clipboard::Inbound;
use super::{Hub, peer::Task};
use crate::bulk::{Lost, Receiver, Target};
use crate::files::Spool;
use crate::ipc::{Node, Tell, tell};
use crate::link::Set;
use crate::wire::messages::FileNotice;

/// Os mesmos limites da caixa de entrada do programa.
const MAX_SIZE: u64 = 128 << 20;
const MAX_WAITING: usize = 20;
const REPORT_EVERY: Duration = Duration::from_millis(200);

/// Recebe para uma pasta de espera: quem decide se o ficheiro fica é a pessoa, no programa.
pub fn receiver(node: &Node, dir: &Path, links: Arc<Set>, clip: Arc<Inbound>) -> Receiver {
    let (dir, node) = (dir.join("remote-inbox"), node.id.clone());
    let open = move |notice: &FileNotice| {
        if notice.clip.is_some() {
            return clip.open(notice);
        }
        let (name, size) = (notice.name.as_str(), notice.size);
        if size > MAX_SIZE {
            return Err("o ficheiro passa do limite de 128 MB".to_string());
        }
        if size == 0 {
            return Err("o ficheiro está vazio".to_string());
        }
        if std::fs::read_dir(&dir).map_or(0, |files| files.count()) >= MAX_WAITING {
            return Err("o outro computador tem demasiados ficheiros por aceitar".to_string());
        }
        // O nome nunca escolhe onde o ficheiro fica aqui (`Spool` grava sempre com um nome ao
        // acaso); isto é só o que se mostra à pessoa e, se vier de uma pasta largada na janela de
        // projeção, o que o lado que aceita usa para voltar a criar essa pasta.
        let name = safe_relative_name(name);
        let node = node.clone();
        let done = move |path: PathBuf| tell(&Tell::Received { node: &node, name: &name, path, size });
        Spool::create(&dir, size, done)
            .map(|spool| Box::new(spool) as Box<dyn Target>)
            .map_err(|_| "o outro computador não conseguiu guardar o ficheiro".into())
    };
    Receiver::new(links, Box::new(open))
}

/// Sem `..`, sem carateres de controlo, cada nível (pasta ou ficheiro) com um nome só seu; o que
/// sobra depois de limpo nunca sai da pasta onde for recriado.
fn safe_relative_name(name: &str) -> String {
    let level = |raw: &str| -> String {
        let cleaned: String = raw.chars().filter(|c| !c.is_control()).take(180).collect();
        match cleaned.trim_matches(['.', ' ']) {
            "" => "ficheiro".into(),
            clean => clean.to_string(),
        }
    };
    let levels: Vec<String> = name.split(['/', '\\']).filter(|part| !part.is_empty()).map(level).take(12).collect();
    if levels.is_empty() { "ficheiro".into() } else { levels.join("/") }
}

fn failed(id: &str, error: String, offline: bool) {
    tell(&Tell::Transfer { id, sent: 0, done: true, error, offline });
}

impl Hub {
    pub fn send_file(&mut self, id: String, node: &str, path: PathBuf, name: String) {
        let Some(peer) = self.peers.get_mut(node).filter(|peer| peer.connected() && !peer.node.mobile) else {
            return failed(&id, "o outro nó não está ligado".into(), true);
        };
        let (sender, key) = (peer.sender.clone(), id.clone());
        let work = async move {
            let report = |sent, done, error, offline| tell(&Tell::Transfer { id: &id, sent, done, error, offline });
            let mut file = match tokio::fs::File::open(&path).await {
                Ok(file) => file,
                Err(problem) => return report(0, true, format!("não foi possível ler o ficheiro: {problem}"), false),
            };
            let size = file.metadata().await.map_or(0, |data| data.len());
            let last = std::sync::Mutex::new(Instant::now());
            let moved = |sent| {
                let mut last = last.lock().unwrap();
                if last.elapsed() >= REPORT_EVERY {
                    *last = Instant::now();
                    report(sent, false, String::new(), false);
                }
            };
            match sender.send(&mut file, &name, size, moved).await {
                Ok(()) => report(size, true, String::new(), false),
                Err(problem) => report(0, true, format!("{problem:#}"), problem.is::<Lost>()),
            }
        };
        peer.sending.insert(key, Task::spawn(work));
    }

    pub fn cancel_file(&mut self, id: &str) {
        for peer in self.peers.values_mut() {
            if peer.sending.remove(id).is_some() {
                failed(id, "cancelado".into(), false);
            }
        }
    }
}
