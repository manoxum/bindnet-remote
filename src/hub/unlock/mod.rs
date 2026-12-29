//! Voltar a entrar num nó cujo ecrã se apagou: o PIN ou a senha que o Bindnet deu a este computador
//! acende-o. O bloqueio do próprio aparelho resolve-se no ecrã dele, com o rato. Quem confere é
//! sempre o nó; aqui não se guarda nem se regista o que a pessoa escreveu.
mod proof;

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use super::{Hub, Peer};
use crate::link::Session;
use crate::wire::frames::{LOCKED, UNLOCK, VIEW, VIEW_INFO};
use crate::wire::messages::{Greeting, ViewInfo, encode};

/// O que a janela envia; apaga-se da memória ao largar.
#[derive(Deserialize)]
struct Typed {
    secret: String,
}

impl Drop for Typed {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

#[derive(Serialize)]
struct Request<'a> {
    entry: &'a str,
    proof: &'a str,
}

const LONGEST: usize = 256;

impl Peer {
    /// Falta o PIN ou a senha do Bindnet, e há por onde os enviar.
    pub fn asks(&self) -> bool {
        let reaches = self.node.is_mine_to_control() || !self.node.display.is_empty();
        self.greeting.as_ref().is_some_and(|greeting| !greeting.gate.is_empty()) && reaches && self.links.of(Session::Control).is_some()
    }

    /// Falta o PIN do Bindnet: nem o cabo, que não passa pelo app, mostra ou mexe.
    pub fn gated(&self) -> bool {
        self.barred
    }

    /// O que ele diz de si agora; devolve se estava fechado.
    pub(super) fn meet(&mut self, greeting: Greeting) -> bool {
        // Fechado conta mesmo que o app tenha caído entretanto: ao abrir, a imagem volta sozinha.
        let before = self.barred;
        self.barred = !greeting.gate.is_empty();
        self.greeting = Some(greeting);
        before
    }

    /// Fechado e sem o app do outro lado: ninguém pode conferir o PIN.
    pub(super) fn explain_bar(&self, kind: u8) {
        if let (VIEW, false, Some((_, window))) = (kind, self.asks(), &self.window) {
            let error = if self.node.mobile {
                "O ecrã do outro nó apagou-se. Abra lá o Bindnet para poder voltar a entrar.".into()
            } else {
                "O outro computador pede autorização: autorize lá esta sessão.".into()
            };
            window.send(VIEW_INFO, &encode(&ViewInfo { error, ..ViewInfo::default() }));
        }
    }

    pub(super) fn tell_bar(&self) {
        if let Some((_, window)) = &self.window {
            window.send(LOCKED, &[self.asks().into()]);
        }
    }

    /// A pessoa escreveu na janela o que faltava.
    pub(super) fn enter(&self, data: &[u8]) {
        if !self.asks() {
            return;
        }
        let Ok(typed) = serde_json::from_slice::<Typed>(data) else { return };
        if typed.secret.is_empty() || typed.secret.len() > LONGEST {
            return;
        }
        let (Some(secret), Some(greeting)) = (self.node.secret(), &self.greeting) else { return };
        let (links, node, code) = (self.links.clone(), self.node.id.clone(), greeting.gate.clone());
        tokio::task::spawn_blocking(move || {
            let proof = proof::proof(&typed.secret, &node, &secret.key, &code);
            links.send(UNLOCK, serde_json::to_vec(&Request { entry: &code, proof: &proof }).unwrap_or_default());
        });
    }
}

impl Hub {
    pub(super) fn unlock(&mut self, node: &str, data: &[u8]) {
        if let Some(peer) = self.peers.get(node) {
            peer.enter(data);
        }
    }

    /// O nó disse que fechou ou abriu: a imagem acaba ou volta sem a pessoa a pedir.
    pub(super) fn bar_changed(&mut self, node: &str, before: bool) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        if peer.gated() {
            peer.recording = None;
        } else if before {
            self.view_again(node);
        }
    }
}
