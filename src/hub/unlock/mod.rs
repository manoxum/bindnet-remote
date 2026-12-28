//! Voltar a entrar num nó cujo ecrã se apagou ou bloqueou: primeiro o PIN ou a senha que o Bindnet
//! deu a este computador, depois, se o aparelho tiver o seu, também esse. Quem confere é sempre o
//! nó; aqui não se guarda nem se regista o que a pessoa escreveu.
mod proof;

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use super::{Hub, Peer};
use crate::link::Session;
use crate::wire::frames::{LOCKED, UNLOCK, VIEW, VIEW_INFO};
use crate::wire::messages::{Greeting, ViewInfo, encode};

/// O que falta escrever.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    /// O PIN ou a senha do Bindnet.
    Entry,
    /// O PIN ou a senha do próprio aparelho.
    Device,
}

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

#[derive(Default, Serialize)]
struct Request<'a> {
    entry: &'a str,
    proof: &'a str,
    device: &'a str,
}

const LONGEST: usize = 256;

impl Peer {
    pub fn step(&self) -> Option<Step> {
        let greeting = self.greeting.as_ref().filter(|_| self.node.is_mine_to_control() && self.links.of(Session::Control).is_some())?;
        match (greeting.gate.is_empty(), greeting.locked) {
            (false, _) => Some(Step::Entry),
            (true, true) => Some(Step::Device),
            _ => None,
        }
    }

    /// Falta o PIN do Bindnet: nem o cabo, que não passa pelo app, mostra ou mexe.
    pub fn gated(&self) -> bool {
        self.barred
    }

    /// O que ele diz de si agora; devolve o passo em que estava.
    pub(super) fn meet(&mut self, greeting: Greeting) -> Option<Step> {
        // Fechado conta mesmo que o app tenha caído entretanto: ao abrir, a imagem volta sozinha.
        let before = if self.barred { Some(Step::Entry) } else { self.step() };
        self.barred = !greeting.gate.is_empty();
        self.greeting = Some(greeting);
        before
    }

    /// Fechado e sem o app do outro lado: ninguém pode conferir o PIN.
    pub(super) fn explain_bar(&self, kind: u8) {
        if let (VIEW, None, Some((_, window))) = (kind, self.step(), &self.window) {
            let error = "O ecrã do outro nó apagou-se. Abra lá o Bindnet para poder voltar a entrar.".into();
            window.send(VIEW_INFO, &encode(&ViewInfo { error, ..ViewInfo::default() }));
        }
    }

    pub(super) fn tell_step(&self) {
        if let Some((_, window)) = &self.window {
            window.send(LOCKED, &serde_json::to_vec(&self.step()).unwrap_or_default());
        }
    }

    /// A pessoa escreveu na janela o que faltava.
    pub(super) fn enter(&self, data: &[u8]) {
        let Some(step) = self.step() else { return };
        let Ok(typed) = serde_json::from_slice::<Typed>(data) else { return };
        if typed.secret.is_empty() || typed.secret.len() > LONGEST {
            return;
        }
        let send = |links: &crate::link::Set, request: Request| links.send(UNLOCK, serde_json::to_vec(&request).unwrap_or_default());
        if step == Step::Device {
            send(&self.links, Request { device: &typed.secret, ..Request::default() });
            return;
        }
        let (Some(secret), Some(greeting)) = (self.node.secret(), &self.greeting) else { return };
        let (links, node, code) = (self.links.clone(), self.node.id.clone(), greeting.gate.clone());
        tokio::task::spawn_blocking(move || {
            let proof = proof::proof(&typed.secret, &node, &secret.key, &code);
            send(&links, Request { entry: &code, proof: &proof, ..Request::default() });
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
    pub(super) fn step_changed(&mut self, node: &str, before: Option<Step>) {
        let Some(peer) = self.peers.get_mut(node) else { return };
        match (before, peer.step()) {
            (_, Some(Step::Entry)) => peer.recording = None,
            // Entrou: a imagem começa já, mesmo que ainda falte o PIN do aparelho.
            (Some(before), now) if now != Some(before) => self.view_again(node),
            _ => {}
        }
    }
}
