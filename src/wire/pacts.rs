//! Que versão do aperto de mão cada acordo já falou. Depois de um par falar a versão 2, a 1 fica
//! recusada nesse acordo: ninguém pelo meio os faz recuar, e um pedido antigo guardado não serve.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use sha2::{Digest, Sha256};

use super::conn::Secret;

pub const OLD: u8 = 1;
pub const NEW: u8 = 2;
const FILE: &str = "handshakes.json";

/// O que se sabe do outro lado de um acordo.
#[derive(Clone, Copy, PartialEq)]
enum Known {
    /// Disse saber a versão 2, ou é a vez de a experimentar.
    Said,
    /// Já se falou a versão 2: vale para sempre neste acordo.
    Settled,
}

#[derive(Default)]
struct Pacts {
    file: Option<PathBuf>,
    known: BTreeMap<String, Known>,
}

static PACTS: Mutex<Pacts> = Mutex::new(Pacts { file: None, known: BTreeMap::new() });

fn pacts() -> MutexGuard<'static, Pacts> {
    PACTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Um acordo, sem dizer qual: o resumo não revela a chave nem o número dele.
#[derive(Clone, Debug, PartialEq)]
pub struct Pact(String);

impl Pact {
    pub fn of(secret: &Secret) -> Pact {
        let digest = Sha256::new().chain_update(b"bindnet-pact").chain_update(secret.id).chain_update(secret.key).finalize();
        Pact(digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect())
    }

    /// A versão com que se liga agora.
    pub fn version(&self) -> u8 {
        if pacts().known.contains_key(&self.0) { NEW } else { OLD }
    }

    pub fn refuses_old(&self) -> bool {
        pacts().known.get(&self.0) == Some(&Known::Settled)
    }

    /// O outro lado apresentou-se num canal já autenticado, ou pediu a versão 2.
    pub fn heard(&self, version: u8) {
        let mut pacts = pacts();
        if version >= NEW {
            pacts.known.entry(self.0.clone()).or_insert(Known::Said);
        } else if pacts.known.get(&self.0) == Some(&Known::Said) {
            pacts.known.remove(&self.0);
        }
    }

    /// Recusou sem dizer porquê: da próxima experimenta-se a outra versão, se ainda for possível.
    pub fn refused(&self, version: u8) {
        self.heard(if version == OLD { NEW } else { OLD });
    }

    /// Os dois provaram ter as chaves da versão 2.
    pub fn settle(&self) {
        let mut pacts = pacts();
        if pacts.known.insert(self.0.clone(), Known::Settled) != Some(Known::Settled) {
            pacts.save();
        }
    }
}

impl Pacts {
    fn save(&self) {
        let Some(file) = &self.file else { return };
        let settled: Vec<&String> = self.known.iter().filter(|(_, known)| **known == Known::Settled).map(|(name, _)| name).collect();
        let text = serde_json::to_vec(&settled).unwrap_or_default();
        if let Err(problem) = crate::files::replace_private(file, &text) {
            eprintln!("não ficou guardado que versão do aperto de mão se usa: {problem}");
        }
    }
}

/// Lê o que ficou da última vez.
pub fn load(dir: &Path) {
    let file = dir.join(FILE);
    let settled: Vec<String> = std::fs::read(&file).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
    let mut pacts = pacts();
    pacts.known.extend(settled.into_iter().map(|name| (name, Known::Settled)));
    pacts.file = Some(file);
}

/// Esquece os acordos que acabaram.
pub fn keep(secrets: &[Secret]) {
    let names: Vec<Pact> = secrets.iter().map(Pact::of).collect();
    let mut pacts = pacts();
    // Sem ficheiro só nos testes, que correm todos no mesmo processo.
    if pacts.file.is_none() {
        return;
    }
    let before = pacts.known.len();
    pacts.known.retain(|name, _| names.iter().any(|pact| pact.0 == *name));
    if pacts.known.len() != before {
        pacts.save();
    }
}
