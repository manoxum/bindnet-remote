//! O que se regista para saber porque o rato não passa ou volta: uma linha por acontecimento,
//! nunca por movimento, e sem teclas nem endereços.
use super::{Hub, Peer};
use crate::input::{Barrier, Input};

impl Peer {
    /// Porque é que o rato daqui não pode ir para este nó; `None` se pode.
    pub(in crate::hub) fn unusable(&self) -> Option<&'static str> {
        let why = match &self.greeting {
            _ if !self.node.enabled => "desligado na grelha",
            _ if !self.node.is_mine_to_control() => "o acordo não deixa este computador controlá-lo",
            _ if self.unseated.view => "retirado da grelha",
            _ if self.is_my_monitor() => "está a ser monitor extra deste computador",
            _ if self.gated() => "falta o PIN ou a senha dele",
            _ if self.reachable().is_some() => return None,
            None => "ainda não se apresentou (sem canal)",
            Some(greeting) if !greeting.accepts => "ele diz que não se deixa controlar (permissão do sistema ou acordo do lado dele)",
            Some(_) => "sem canal de controlo ou sem tamanho do ecrã",
        };
        Some(why)
    }
}

/// A sessão do sistema que o próprio agente fecha não traz problema nenhum: diz-se a razão.
fn closed_because(wished: bool, agreed: bool) -> &'static str {
    match (wished, agreed) {
        (true, _) => "(à espera da sessão do sistema)",
        (false, true) => "(ninguém ligado há 60 s: a sessão do sistema fecha e volta sozinha quando alguém ligar)",
        (false, false) => "(nenhum acordo deixa controlar este computador)",
    }
}

impl Hub {
    /// Chegou a entrada de um nó: aceite, ou o que a recusa.
    pub(super) fn note_enter(&self, node: &str) {
        let Some(peer) = self.peers.get(node) else { return };
        let outcome = match () {
            _ if !peer.node.controls_me() => "recusada: o acordo não o deixa controlar este computador",
            _ if self.session.locks.held(node) => "recusada: trancado, falta o PIN ou a senha daqui",
            _ if !self.admits(node) => "recusada: já cá está o máximo de pessoas",
            _ if !peer.node.drives_me() => "recusada: este computador só o deixa ver",
            _ if !self.ready => "recebida, mas o sistema ainda não deu a permissão para mexer aqui",
            _ if self.shuts_out(node) => "recusada: ecrã seguro (UAC ou bloqueio) à frente",
            _ => "aceite",
        };
        eprintln!("entrada de {}: {outcome}", peer.node.name);
    }

    /// Muda o que o sistema deixa fazer aqui.
    pub(super) fn note_host(&self, ready: bool, problem: &str) {
        if (ready, problem) != (self.ready, self.problems.host.as_str()) {
            let wanted = self.peers.values().any(|peer| peer.node.controls_me());
            let why = if ready || !problem.is_empty() { problem } else { closed_because(self.wanted.borrow().is_some(), wanted) };
            eprintln!("este computador pode ser controlado: {} {why}", if ready { "sim" } else { "não" });
        }
    }

    /// O que a captura conta e merece registo; diz se era só isso.
    pub(super) fn note_input(&self, input: &Input) -> bool {
        match input {
            Input::Note(text) => {
                eprintln!("captura: {text}");
                return true;
            }
            Input::Blocked(Barrier::Secure) => eprintln!("ecrã seguro (UAC ou bloqueio): o sistema não aceita gestos"),
            Input::Blocked(Barrier::Window) => eprintln!("janela de administrador em foco: não aceita teclas; o rato continua"),
            Input::Blocked(Barrier::None) => eprintln!("a janela de administrador ou o ecrã seguro saiu do foco"),
            Input::Deactivated if self.pilot.driving() => eprintln!("rato volta: o sistema devolveu-o"),
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::closed_because;

    #[test]
    fn a_closed_session_always_says_why() {
        assert!(closed_because(false, true).contains("60 s"));
        assert!(closed_because(false, false).contains("nenhum acordo"));
        assert!(closed_because(true, true).contains("à espera"));
    }
}
