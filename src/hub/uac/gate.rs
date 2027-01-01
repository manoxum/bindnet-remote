//! No controlado: a quem se deixa assinar. Isto só evita deixar alguém sem rato; quem decide é o ajudante.
use bindnet_uac::{Mode, PublicKey};
use tokio::time::Instant;

use crate::hub::Hub;

impl Hub {
    pub(in crate::hub) fn uac_gesture(&mut self, node: &str, message: Vec<u8>) {
        // Quem só vê não mexe, seja qual for o ecrã.
        let Some(peer) = self.peers.get(node).filter(|peer| peer.node.drives_me()) else { return };
        // Sem o rato dele cá, só pode recusar um UAC.
        if !peer.entered && !self.only_refuses(node, &message) {
            return;
        }
        if let Some(mode @ (Mode::Window | Mode::Lock)) = self.uac_mode() {
            if !self.uac_serves(node) {
                return;
            }
            if !self.uac.proven.contains(node) {
                match allows(mode, &message) {
                    Some(true) if self.uac.proven.is_empty() => _ = self.uac.proven.insert(node.into()),
                    Some(true) => {
                        self.uac.late.insert(node.into());
                        return self.uac_unserved(node);
                    }
                    Some(false) => return self.uac_refuse(node),
                    None => return,
                }
            }
            if let Some(peer) = self.peers.get_mut(node) {
                peer.last_gesture = Some(Instant::now());
                peer.links.used();
            }
        }
        #[cfg(windows)]
        crate::input::uac_forward(message);
    }

    /// A chave dele não está autorizada: volta aos gestos comuns, que nas outras janelas servem.
    fn uac_refuse(&mut self, node: &str) {
        eprintln!("janela de administrador ou ecrã bloqueado: um nó não está autorizado a mexer");
        self.uac.refused.insert(node.into());
        self.uac_unserved(node);
    }

    fn uac_unserved(&mut self, node: &str) {
        self.send_uac(node);
        self.retell_blocked(node);
    }

    /// Saiu, caiu ou foi mandado para casa: o ajudante larga o que ele tinha premido.
    pub(in crate::hub) fn uac_left(&mut self, node: &str) {
        if self.uac.proven.remove(node) {
            #[cfg(windows)]
            crate::input::uac_close();
        }
    }
}

#[cfg(all(windows, not(test)))]
pub(super) use crate::input::uac_allows as allows;
#[cfg(all(windows, not(test)))]
use crate::input::uac_knows;

/// Se esta chave está autorizada para o que está agora à frente, deste modo.
pub(super) fn knows(mode: Mode, key: &PublicKey) -> bool {
    #[cfg(all(windows, not(test)))]
    return uac_knows(mode, key);
    #[cfg(test)]
    return {
        _ = mode;
        AUTHORIZED.with_borrow(|keys| keys.contains(key))
    };
    #[cfg(all(not(windows), not(test)))]
    {
        _ = (mode, key);
        false
    }
}

/// Se esta chave está autorizada a ver os UAC daqui.
pub(super) fn knows_view(key: &PublicKey) -> bool {
    #[cfg(all(windows, not(test)))]
    return crate::input::uac_knows_view(key);
    #[cfg(test)]
    return AUTHORIZED.with_borrow(|keys| keys.contains(key));
    #[cfg(all(not(windows), not(test)))]
    {
        _ = key;
        false
    }
}

/// Para o ajudante que oferece a visão de um UAC.
pub(super) fn view_forward(message: Vec<u8>) {
    #[cfg(all(windows, not(test)))]
    crate::input::uac_view_forward(message);
    #[cfg(test)]
    FORWARDED.with_borrow_mut(|all| all.push(Some(message)));
    #[cfg(all(not(windows), not(test)))]
    drop(message);
}

pub(super) fn view_close() {
    #[cfg(all(windows, not(test)))]
    crate::input::uac_view_close();
    #[cfg(test)]
    FORWARDED.with_borrow_mut(|all| all.push(None));
}

// O que os testes veem chegar ao ajudante; `None`: fechou-se o canal.
#[cfg(test)]
thread_local! { pub static FORWARDED: std::cell::RefCell<Vec<Option<Vec<u8>>>> = const { std::cell::RefCell::new(vec![]) }; }

/// Fora do Windows não há ajudante; os testes, em qualquer sistema, dizem a chave que ele autorizava.
#[cfg(any(not(windows), test))]
pub(super) fn allows(mode: Mode, message: &[u8]) -> Option<bool> {
    #[cfg(test)]
    return Some(bindnet_uac::signed_by(mode, &AUTHORIZED.with_borrow(Clone::clone), message));
    #[cfg(not(test))]
    return {
        _ = (mode, message);
        None
    };
}

#[cfg(test)]
thread_local! { pub static AUTHORIZED: std::cell::RefCell<Vec<bindnet_uac::PublicKey>> = const { std::cell::RefCell::new(vec![]) }; }
