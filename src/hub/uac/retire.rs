//! Encerrar o acordo retira a autorização de ver os UAC deste Windows. Quem a guarda é o `bindnet-uac`, em HKLM; aqui
//! guarda-se em que acordo se deu cada uma, e pede-se ao serviço que tire as dos que acabaram, também ao arrancar.
use std::io::ErrorKind::NotFound;
use std::path::Path;
use std::time::Duration;

use bindnet_uac::{PublicKey, parse_key};
use tokio::time::Instant;

use super::keys::{keep, name};
use super::offer::hex;
use super::scope::agreement;
use crate::hub::Hub;
use crate::ipc::Node;

const SOON: Duration = Duration::from_secs(3);
const LATER: Duration = Duration::from_secs(30);
/// Com o serviço parado não se insiste tão depressa.
const QUICK: u32 = 10;

#[derive(Default)]
pub struct Retiring {
    /// O nome em ficheiro e a marca de cada acordo em vigor.
    agreements: Vec<(String, String)>,
    /// Quando se volta a ver; `None`: nada por retirar, ou ainda não se sabe que acordos há.
    next: Option<Instant>,
    tries: u32,
}

/// O que se deu num acordo que já não existe.
#[derive(Debug, PartialEq)]
struct Due {
    node: String,
    line: String,
    viewer: PublicKey,
}

fn lines(dir: &Path, name: &str) -> std::io::Result<Vec<String>> {
    match std::fs::read_to_string(dir.join("uac").join(format!("{name}.viewer"))) {
        Ok(text) => Ok(text.lines().map(String::from).collect()),
        Err(problem) if problem.kind() == NotFound => Ok(vec![]),
        Err(problem) => Err(problem),
    }
}

/// Antes de autorizar. `false`: não ficou guardado, ou a mesma chave ainda espera que a retirem de um acordo anterior.
pub fn record(dir: &Path, node: &str, key: &str, viewer: &PublicKey) -> bool {
    let (Some(name), viewer) = (name(node), hex(viewer)) else { return false };
    let Ok(mut all) = lines(dir, &name) else { return false };
    let line = format!("{} {viewer}", agreement(key));
    if all.contains(&line) {
        return true;
    }
    if all.iter().any(|one| one.ends_with(&viewer)) {
        return false;
    }
    all.push(line);
    keep(dir, node, "viewer", all.join("\n").as_bytes()).is_ok()
}

fn due(dir: &Path, agreements: &[(String, String)]) -> Vec<Due> {
    let mut due = vec![];
    for file in std::fs::read_dir(dir.join("uac")).into_iter().flatten().flatten().map(|file| file.path()) {
        let Some(node) = file.file_stem().and_then(|name| name.to_str()).filter(|_| file.extension().is_some_and(|kind| kind == "viewer")) else { continue };
        let now = agreements.iter().find(|(name, _)| name == node).map(|(_, mark)| mark.as_str());
        for line in lines(dir, node).unwrap_or_default() {
            if let Some((mark, viewer)) = line.split_once(' ')
                && Some(mark) != now
                && let Some(viewer) = parse_key(viewer)
            {
                due.push(Due { node: node.into(), line: line.clone(), viewer });
            }
        }
    }
    due
}

/// Já não está autorizado: deixa de haver o que retirar.
fn settle(dir: &Path, due: &Due) {
    let Ok(mut all) = lines(dir, &due.node) else { return };
    all.retain(|line| *line != due.line);
    let _ = if all.is_empty() {
        std::fs::remove_file(dir.join("uac").join(format!("{}.viewer", due.node)))
    } else {
        keep(dir, &due.node, "viewer", all.join("\n").as_bytes())
    };
}

impl Hub {
    /// `listed`: é mesmo a lista do servidor. Sem ela, um nó em falta não quer dizer que o acordo acabou.
    pub(in crate::hub) fn uac_agreements(&mut self, listed: bool, nodes: &[Node]) {
        let agreements = nodes.iter().filter_map(|node| Some((name(&node.id)?, agreement(&node.key)))).collect();
        self.uac.retire = Retiring { agreements, next: listed.then(Instant::now), tries: 0 };
        self.uac_retire_tick();
    }

    pub(in crate::hub) fn uac_retire_tick(&mut self) {
        let retire = &mut self.uac.retire;
        if retire.next.is_none_or(|next| Instant::now() < next) {
            return;
        }
        let due = due(&self.dir, &retire.agreements);
        retire.tries += 1;
        let wait = if retire.tries > QUICK { LATER } else { SOON };
        retire.next = (!due.is_empty()).then(|| Instant::now() + wait);
        for due in &due {
            // Só se risca depois de se ver que saiu, e não por o serviço o dizer. Sem se conseguir ler, fica.
            match listed(&due.viewer) {
                Some(true) => ask(due.viewer),
                Some(false) => settle(&self.dir, due),
                None => {}
            }
        }
    }
}

#[cfg(all(windows, not(test)))]
fn listed(viewer: &PublicKey) -> Option<bool> {
    crate::input::uac_listed(viewer)
}

#[cfg(all(windows, not(test)))]
fn ask(viewer: PublicKey) {
    tokio::spawn(crate::input::uac_retire(viewer));
}

#[cfg(all(not(windows), not(test)))]
fn listed(_: &PublicKey) -> Option<bool> {
    Some(false)
}

#[cfg(all(not(windows), not(test)))]
fn ask(_: PublicKey) {}

/// Nos testes: o que está autorizado (`None`: não se consegue ler) e o que se pediu para tirar.
#[cfg(test)]
thread_local! { pub static RETIRED: std::cell::RefCell<(Option<Vec<PublicKey>>, Vec<PublicKey>)> = const { std::cell::RefCell::new((Some(vec![]), vec![])) }; }

#[cfg(test)]
fn listed(viewer: &PublicKey) -> Option<bool> {
    RETIRED.with_borrow(|(listed, _)| listed.as_ref().map(|all| all.contains(viewer)))
}

#[cfg(test)]
fn ask(viewer: PublicKey) {
    RETIRED.with_borrow_mut(|(_, asked)| asked.push(viewer));
}

#[cfg(test)]
mod tests;
