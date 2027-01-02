//! Que nós têm de voltar a mostrar o PIN ou a senha deste computador. Um nó trancado fica
//! sem nada do que é daqui; só se apresenta e envia a prova.
use std::collections::BTreeMap;
use std::time::Duration;

use super::rule::Moment;
use crate::ipc::{Node, SessionRule};

/// Sem notícias este tempo, mesmo sem o canal ter caído, o computador esteve suspenso ou parado.
const STALL: Duration = Duration::from_secs(10);
/// Uma autorização um pouco anterior ao agente é a que o fez arrancar.
const BEFORE_START: u64 = 30_000;
/// Entre duas provas do mesmo nó.
const BETWEEN_PROOFS: Duration = Duration::from_secs(1);

struct Seen {
    at: Duration,
    boot: String,
    authorized_at: u64,
}

#[derive(Default)]
struct State {
    rule: SessionRule,
    /// Autorização já gasta por uma falha: só uma mais nova abre.
    spent: u64,
    seen: Option<Seen>,
    dropped: bool,
    locked: bool,
    /// A entrada que a prova tem de repetir; vazia se estiver aberto.
    code: String,
    proved: Option<Duration>,
}

impl State {
    fn judge(&self, started: u64, wall: u64) -> bool {
        let at = self.rule.authorized_at;
        at == 0 || at <= self.spent || at + BEFORE_START < started || self.rule.expired(Duration::from_millis(wall.saturating_sub(at)))
    }
}

pub struct Locks {
    /// Quando este agente arrancou: o que foi autorizado antes perdeu-se com os serviços.
    started: u64,
    nodes: BTreeMap<String, State>,
}

/// O nó chega a alguma coisa deste computador.
fn reaches_me(node: &Node) -> bool {
    node.controls_me() || !node.display.is_empty()
}

/// Tira do acordo tudo o que é daqui; o que este computador faz no outro fica.
fn strip(node: &mut Node) {
    node.mode = if node.is_mine_to_control() { "send".into() } else { String::new() };
    node.display = String::new();
    (node.clipboard, node.clipboard_files) = (false, false);
}

impl Locks {
    pub fn new(started: u64) -> Locks {
        Locks { started, nodes: BTreeMap::new() }
    }

    /// Aplica a regra à lista do painel; devolve os que ficaram agora trancados.
    pub fn restrict(&mut self, nodes: &mut [Node], wall: u64) -> Vec<String> {
        self.nodes.retain(|id, _| nodes.iter().any(|node| node.id == *id && node.session.is_some() && reaches_me(node)));
        let mut shut = vec![];
        for node in nodes.iter_mut().filter(|node| reaches_me(node)) {
            let Some(rule) = node.session else { continue };
            let state = self.nodes.entry(node.id.clone()).or_default();
            state.rule = rule;
            let locked = state.judge(self.started, wall);
            if locked && !state.locked {
                let mut raw = [0u8; 16];
                // Sem números aleatórios não há entrada: fica trancado e ninguém prova nada.
                state.code = getrandom::fill(&mut raw).map(|()| raw.iter().map(|byte| format!("{byte:02x}")).collect()).unwrap_or_default();
                shut.push(node.id.clone());
            }
            state.locked = locked;
            if locked {
                strip(node);
            } else {
                state.code.clear();
            }
        }
        shut
    }

    /// O nó está cá, com este arranque dele; diz se o que se lhe dá tem de mudar.
    pub fn present(&mut self, id: &str, boot: &str, now: Duration, wall: u64) -> bool {
        let Some(state) = self.nodes.get_mut(id) else { return false };
        if let Some(seen) = &state.seen {
            let gap = now.saturating_sub(seen.at);
            // Um agente antigo não diz o arranque: qualquer queda volta a perguntar.
            let same_asker = !boot.is_empty() && boot == seen.boot;
            let fell = state.dropped || gap > STALL || boot != seen.boot;
            let age = Duration::from_millis(wall.saturating_sub(state.rule.authorized_at));
            // Autorizado já depois da falha: vale.
            if fell && seen.authorized_at == state.rule.authorized_at && !state.rule.resume(&Moment { gap, same_asker, restarted: false, age }) {
                state.spent = state.rule.authorized_at;
            }
        }
        state.seen = Some(Seen { at: now, boot: boot.into(), authorized_at: state.rule.authorized_at });
        state.dropped = false;
        state.judge(self.started, wall) != state.locked
    }

    /// Passaram as horas com a ligação de pé (ou sem ela).
    pub fn overdue(&self, wall: u64) -> bool {
        self.nodes.values().any(|state| state.judge(self.started, wall) != state.locked)
    }

    pub fn lost(&mut self, id: &str) {
        if let Some(state) = self.nodes.get_mut(id) {
            state.dropped = state.seen.is_some();
        }
    }

    pub fn locked(&self, id: &str) -> bool {
        self.nodes.get(id).is_some_and(|state| state.locked)
    }

    #[cfg(test)]
    pub fn hold(&mut self, id: &str) {
        self.nodes.entry(id.into()).or_default().locked = true;
    }

    /// Trancado, ou acabado de voltar sem ainda dizer quem é.
    pub fn held(&self, id: &str) -> bool {
        self.nodes.get(id).is_some_and(|state| state.locked || state.dropped)
    }

    pub fn code(&self, id: &str) -> &str {
        self.nodes.get(id).map_or("", |state| &state.code)
    }

    /// A prova é para a entrada de agora, e não chegou outra há instantes.
    pub fn takes_proof(&mut self, id: &str, entry: &str, now: Duration) -> bool {
        let Some(state) = self.nodes.get_mut(id).filter(|state| state.locked && !state.code.is_empty() && state.code == entry) else { return false };
        if state.proved.is_some_and(|last| now.saturating_sub(last) < BETWEEN_PROOFS) {
            return false;
        }
        state.proved = Some(now);
        true
    }
}

#[cfg(test)]
mod tests;
