//! Enquanto há teclas ou botões premidos no outro lado, diz-se-lhe quais: sem isso ele larga-os.
use super::super::media::Session;
use super::Set;
use crate::wire::frames::{HELD, codes};

impl Set {
    /// Poucos octetos, e só com alguma coisa premida.
    pub fn confirm_held(&self) {
        let mut state = self.state.lock().unwrap();
        if state.held.is_empty() {
            return;
        }
        if let Some(link) = state.choose(Session::Control) {
            link.send(HELD, codes(state.held.iter().copied()));
        }
    }
}
