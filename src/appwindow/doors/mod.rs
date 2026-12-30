//! As portas de transferência que o sistema mostra: uma por lado com vizinho, com o nome dele.
//! Quem desenha e vê o arrasto é o sistema (extensão do GNOME, fio próprio no Windows).
use crate::wire::frames::Side;

#[cfg(target_os = "linux")]
mod gnome;
#[cfg(target_os = "linux")]
pub use gnome::{file_drag, gone, greet, heard, shown};

#[cfg(any(windows, test))]
pub mod art;

/// Uma por lado, sempre na mesma ordem: senão a porta redesenhava-se sem nada ter mudado.
pub fn one_per_side(mut doors: Vec<(Side, String)>) -> Vec<(Side, String)> {
    doors.sort_by_key(|(side, _)| *side as u8);
    doors.dedup_by_key(|(side, _)| *side as u8);
    doors
}

pub fn tell(doors: Vec<(Side, String)>) {
    let _doors = one_per_side(doors);
    #[cfg(all(target_os = "linux", not(test)))]
    gnome::tell(&_doors);
    #[cfg(all(windows, not(test)))]
    crate::appwindow::windows::portal::set(_doors);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_door_per_side_in_a_stable_order() {
        let named = |side, name: &str| (side, name.to_string());
        let doors = one_per_side(vec![named(Side::Right, "Sala"), named(Side::Left, "Cave"), named(Side::Right, "Outro")]);
        assert_eq!(doors, [named(Side::Left, "Cave"), named(Side::Right, "Sala")]);
    }
}
