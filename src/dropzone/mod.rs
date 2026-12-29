//! A faixa na borda onde se largam ficheiros para o computador desse lado, ou por onde o arrasto
//! atravessa para lá (empurrando até ao extremo do ecrã). Só existe enquanto há um
//! botão premido junto a uma borda que dá para quem os recebe: em repouso não há janela nem relógio,
//! e no movimento do rato não se faz nada.
use std::path::PathBuf;

use crate::wire::frames::Side;

#[cfg(all(windows, not(test)))]
mod drop_target;
#[cfg(all(windows, not(test)))]
mod inject;
#[cfg(all(windows, not(test)))]
mod screen;
#[cfg(all(target_os = "linux", not(test)))]
mod linux;
#[cfg(all(windows, not(test)))]
mod windows;

#[cfg(all(windows, not(test)))]
pub use inject::{cancel_drag, released};
#[cfg(all(target_os = "linux", not(test)))]
pub use linux::{aim, ask, can_carry, cancel_drag, carrying, dismiss, released, show};
#[cfg(all(windows, not(test)))]
pub use windows::{aim, ask, can_carry, carrying, dismiss, holds, show};

/// O que a faixa diz e onde fica.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub side: Side,
    pub text: String,
    /// `false`: só explica porque não se pode largar.
    pub accepts: bool,
    /// O nó sabe continuar o arrasto: no extremo do ecrã, atravessa.
    pub carries: bool,
}

/// Quanto o ponteiro tem de ter estado para dentro antes de o extremo do ecrã contar: a faixa abre
/// com ele já encostado, e sem isto atravessava logo, sem deixar largar nela.
#[cfg(any(windows, test))]
const INWARD: i32 = 12;

/// `from_edge`: píxeis entre o ponteiro e o extremo do ecrã. `true`: leva-se o arrasto.
#[cfg(any(windows, test))]
pub fn past(armed: &mut bool, from_edge: i32) -> bool {
    *armed |= from_edge >= INWARD;
    *armed && from_edge <= 2
}

/// Depois de uma faixa em que nada entrou, o rato atravessa sem perguntar durante este tempo.
pub const QUIET: std::time::Duration = std::time::Duration::from_secs(5);

/// O que se fez com os ficheiros na faixa.
#[derive(Debug, PartialEq)]
pub enum Given {
    Nothing,
    /// Nenhum arrasto entrou nela: não era um arrasto de ficheiros, ou o sistema julga premido um
    /// botão que já não está. Sem isto cada passagem voltava a abrir a faixa e trazia o rato.
    Unused,
    /// Largados nela.
    Drop(Vec<PathBuf>),
    /// Levados até ao extremo, com o botão premido.
    Carry(Vec<PathBuf>),
}

#[cfg(test)]
pub use other::{CANCELLED, CARRIED, DROPPED, RELEASED, SHOWN, UNUSED};
/// Onde não há faixa (macOS) e nos ensaios, que não abrem janelas.
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
pub use other::{aim, ask, can_carry, cancel_drag, carrying, dismiss, released, show};

#[cfg(any(test, not(any(windows, target_os = "linux"))))]
mod other {
    #[cfg(test)]
    use std::path::PathBuf;

    use super::{Given, Zone};
    use crate::wire::frames::Side;

    #[cfg(test)]
    thread_local! {
        /// O que a pessoa larga na próxima faixa, e as faixas que se abriram.
        pub static DROPPED: std::cell::RefCell<Vec<PathBuf>> = Default::default();
        pub static SHOWN: std::cell::RefCell<Vec<Zone>> = Default::default();
        /// A próxima leva o arrasto até ao extremo; e quantos arrastos se cancelaram cá.
        pub static CARRIED: std::cell::Cell<bool> = Default::default();
        pub static UNUSED: std::cell::Cell<bool> = Default::default();
        pub static CANCELLED: std::cell::Cell<u32> = Default::default();
        pub static RELEASED: std::cell::Cell<u32> = Default::default();
    }

    pub fn aim(_sides: impl IntoIterator<Item = Side>) {}

    pub fn ask(_side: Side) {}

    pub fn dismiss() {}

    pub fn carrying(_on: bool) {}

    pub fn released() {
        #[cfg(test)]
        RELEASED.set(RELEASED.get() + 1);
    }

    pub fn can_carry() -> bool {
        true
    }

    pub fn cancel_drag() {
        #[cfg(test)]
        CANCELLED.set(CANCELLED.get() + 1);
    }

    pub fn show(zone: Zone) -> impl Future<Output = Given> + Send + 'static {
        #[cfg(test)]
        let given = {
            let (accepts, carried) = (zone.accepts, zone.carries && CARRIED.get());
            SHOWN.with_borrow_mut(|all| all.push(zone));
            match accepts.then(|| DROPPED.take()).filter(|paths: &Vec<PathBuf>| !paths.is_empty()) {
                Some(paths) if carried => Given::Carry(paths),
                Some(paths) => Given::Drop(paths),
                None if UNUSED.get() => Given::Unused,
                None => Given::Nothing,
            }
        };
        #[cfg(not(test))]
        let given = {
            let _ = zone;
            Given::Nothing
        };
        std::future::ready(given)
    }
}

#[cfg(test)]
mod tests {
    use super::past;

    #[test]
    fn the_edge_only_counts_after_having_been_inward() {
        let mut armed = false;
        assert!([2, 0, 5].into_iter().all(|at| !past(&mut armed, at)), "abre-se já encostado");
        assert!(!past(&mut armed, 30));
        assert!(past(&mut armed, 1));
    }
}
