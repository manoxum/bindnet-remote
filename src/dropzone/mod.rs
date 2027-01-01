//! A faixa na borda onde se largam ficheiros para o computador desse lado, ou por onde o arrasto
//! atravessa para lá (empurrando até ao extremo do ecrã). Só existe enquanto há um
//! botão premido junto a uma borda que dá para quem os recebe: em repouso não há janela nem relógio,
//! e no movimento do rato não se faz nada.
use std::path::PathBuf;

use crate::wire::frames::Side;

#[cfg(all(windows, not(test)))]
mod drop_target;
#[cfg(all(windows, not(test)))]
mod ghost;
#[cfg(all(windows, not(test)))]
mod inject;
#[cfg(all(target_os = "linux", not(test)))]
mod linux;
#[cfg(all(windows, not(test)))]
mod screen;
#[cfg(all(windows, not(test)))]
mod windows;

#[cfg(all(windows, not(test)))]
pub use crate::appwindow::windows::portal::{resumed, returning};
#[cfg(all(windows, not(test)))]
pub(crate) use ghost::card::light;
#[cfg(all(windows, not(test)))]
pub use ghost::{can_take, ghost, hooked, land, preview, skeleton::placed, unghost};
#[cfg(all(target_os = "linux", not(test)))]
pub use linux::{can_take, ghost, land, preview, returning, returning as resumed, unghost};
/// No GNOME é a extensão que põe o visor onde o esqueleto foi largado.
#[cfg(all(target_os = "linux", not(test)))]
pub fn placed() -> Option<(i32, i32)> {
    None
}
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
pub use other::{can_take, ghost, land, placed, preview, resumed, returning, unghost};
/// Do que a referência diz (`nome/ (+2) · computador`): a extensão do primeiro, só letras e
/// números (o texto vem do outro lado e não pode chegar ao sistema como caminho), e se é pasta.
#[cfg(any(windows, test))]
pub fn kind_of(label: &str) -> (&str, bool) {
    let name = label.rsplit_once(" · ").map_or(label, |(name, _)| name);
    let name = name.rsplit_once(" (+").filter(|(_, more)| more.ends_with(')')).map_or(name, |(name, _)| name);
    if name.ends_with('/') {
        return ("", true);
    }
    let plain = |end: &&str| end.len() <= 10 && end.bytes().all(|byte| byte.is_ascii_alphanumeric());
    (name.rsplit_once('.').map(|(_, end)| end).filter(plain).unwrap_or(""), false)
}

#[cfg(all(windows, not(test)))]
pub use inject::{cancel_drag, released};
#[cfg(all(target_os = "linux", not(test)))]
pub use linux::{aim, ask, can_carry, cancel_drag, carrying, dismiss, released, show};
#[cfg(all(windows, not(test)))]
pub use windows::{Catch, aim, ask, can_carry, carrying, dismiss, holds, show};

/// O que a faixa diz e onde fica.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub side: Side,
    pub text: String,
    /// `false`: só explica porque não se pode largar.
    pub accepts: bool,
    /// O nó sabe continuar o arrasto: no extremo do ecrã, atravessa.
    pub carries: bool,
    /// Só apanha os caminhos, cancela o arrasto de cá e fecha; nunca aceita o largar.
    pub take: bool,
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
    /// Apanhados, já com o arrasto de cá cancelado.
    Caught(Vec<PathBuf>),
}

#[cfg(test)]
pub use other::{ASKED, CANCELLED, CARRIED, DROPPED, GHOSTS, LANDS, PREVIEWS, RELEASED, RESUMED, SHOWN, SPOT, TAKES, UNUSED};
/// Onde não há faixa (macOS) e nos ensaios, que não abrem janelas.
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
pub use other::{aim, ask, can_carry, cancel_drag, carrying, dismiss, released, show};
#[cfg(all(windows, test))]
pub use other::{
    catch::{Catch, light},
    hooked,
};

#[cfg(any(test, not(any(windows, target_os = "linux"))))]
mod other;

mod spot;
pub use spot::{Aim, Spot};

#[cfg(test)]
mod tests {
    use super::{kind_of, past};

    #[test]
    fn the_reference_says_what_kind_of_thing_it_is() {
        assert_eq!(kind_of("relatório.pdf (+2) · Sala"), ("pdf", false));
        assert_eq!(kind_of("fotos/ · Sala"), ("", true));
        assert_eq!(kind_of("LEIAME · Sala"), ("", false));
        assert_eq!(kind_of(r"a.\\outro\x · Sala"), ("", false), "nada que pareça um caminho");
    }

    #[test]
    fn the_edge_only_counts_after_having_been_inward() {
        let mut armed = false;
        assert!([2, 0, 5].into_iter().all(|at| !past(&mut armed, at)), "abre-se já encostado");
        assert!(!past(&mut armed, 30));
        assert!(past(&mut armed, 1));
    }
}
