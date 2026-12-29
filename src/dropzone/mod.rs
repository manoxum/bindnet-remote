//! A faixa na borda onde se largam ficheiros para o computador desse lado. Só existe enquanto há um
//! botão premido junto a uma borda que dá para quem os recebe: em repouso não há janela nem relógio,
//! e no movimento do rato não se faz nada.
use crate::wire::frames::Side;

#[cfg(all(target_os = "linux", not(test)))]
mod linux;
#[cfg(all(windows, not(test)))]
mod windows;

#[cfg(all(target_os = "linux", not(test)))]
pub use linux::{aim, ask, dismiss, show};
#[cfg(all(windows, not(test)))]
pub use windows::{aim, ask, dismiss, holds, show};

/// O que a faixa diz e onde fica.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub side: Side,
    pub text: String,
    /// `false`: só explica porque não se pode largar.
    pub accepts: bool,
}

#[cfg(test)]
pub use other::{DROPPED, SHOWN};
/// Onde não há faixa (macOS) e nos ensaios, que não abrem janelas.
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
pub use other::{aim, ask, dismiss, show};

#[cfg(any(test, not(any(windows, target_os = "linux"))))]
mod other {
    use std::path::PathBuf;

    use super::Zone;
    use crate::wire::frames::Side;

    #[cfg(test)]
    thread_local! {
        /// O que a pessoa larga na próxima faixa, e as faixas que se abriram.
        pub static DROPPED: std::cell::RefCell<Vec<PathBuf>> = Default::default();
        pub static SHOWN: std::cell::RefCell<Vec<Zone>> = Default::default();
    }

    pub fn aim(_sides: impl IntoIterator<Item = Side>) {}

    pub fn ask(_side: Side) {}

    pub fn dismiss() {}

    pub fn show(zone: Zone) -> impl Future<Output = Vec<PathBuf>> + Send + 'static {
        #[cfg(test)]
        let dropped = {
            let accepts = zone.accepts;
            SHOWN.with_borrow_mut(|all| all.push(zone));
            if accepts { DROPPED.take() } else { vec![] }
        };
        #[cfg(not(test))]
        let dropped = {
            let _ = zone;
            vec![]
        };
        std::future::ready(dropped)
    }
}
