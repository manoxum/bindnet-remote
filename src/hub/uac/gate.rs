//! No controlado: a quem se deixa assinar. Isto só evita deixar alguém sem rato; quem decide é o ajudante.
use bindnet_uac::Mode;
use tokio::time::Instant;

use crate::hub::Hub;

impl Hub {
    pub(in crate::hub) fn uac_gesture(&mut self, node: &str, message: Vec<u8>) {
        if self.uac_mode() == Some(Mode::Window) {
            if !self.uac_serves(node) {
                return;
            }
            if !self.uac.proven.contains(node) {
                match allows(&message) {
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
        eprintln!("janela de administrador: um nó não está autorizado a mexer nela");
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

#[cfg(windows)]
use crate::input::uac_allows as allows;

/// Fora do Windows não há ajudante; os testes dizem a chave que ele autorizava.
#[cfg(not(windows))]
fn allows(message: &[u8]) -> Option<bool> {
    #[cfg(test)]
    return Some(bindnet_uac::signed_by(Mode::Window, &AUTHORIZED.with_borrow(Clone::clone), message));
    #[cfg(not(test))]
    return {
        _ = message;
        None
    };
}

#[cfg(all(test, not(windows)))]
thread_local! { pub static AUTHORIZED: std::cell::RefCell<Vec<bindnet_uac::PublicKey>> = const { std::cell::RefCell::new(vec![]) }; }
