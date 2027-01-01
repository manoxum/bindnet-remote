//! As portas de transferência que o sistema mostra: uma por lado com vizinho, com o nome dele.
//! Quem desenha e vê o arrasto é o sistema (extensão do GNOME, fio próprio no Windows).
use crate::input::edge::Area;
use crate::wire::frames::Side;

#[cfg(target_os = "linux")]
mod gnome;
#[cfg(target_os = "linux")]
pub use gnome::{file_drag, gone, greet, heard, shown};

#[cfg(any(windows, test))]
pub mod art;

/// Uma porta: o lado, quem está para lá dele, e o monitor daqui a que pertence pela grelha. Sem
/// monitor (a borda por onde alguém entrou), vale em qualquer um.
#[derive(Clone, Debug, PartialEq)]
pub struct Door {
    pub side: Side,
    pub name: String,
    pub on: Option<Area>,
}

/// Uma por lado de cada monitor, sempre na mesma ordem: senão a porta redesenhava-se sem nada ter
/// mudado. A que não diz monitor cobre o lado todo.
pub fn one_per_side(doors: Vec<Door>) -> Vec<Door> {
    let mut found: Vec<Door> = vec![];
    for door in doors {
        if !found.iter().any(|other| other.side == door.side && (other.on.is_none() || other.on == door.on)) {
            found.push(door);
        }
    }
    found.sort_by_key(|door| (door.side as u8, door.on.map(|area| (area.x as i64, area.y as i64))));
    found
}

/// Onde foi largado ou empurrado o que se levava, para o centro saber em que monitor.
#[cfg(target_os = "linux")]
static SPOT: std::sync::Mutex<Option<(f64, f64)>> = std::sync::Mutex::new(None);

#[cfg(target_os = "linux")]
pub fn at(spot: Option<(f64, f64)>) {
    *SPOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = spot;
}

/// No GNOME diz-o a extensão e serve uma vez; no Windows o próprio sistema sabe.
pub fn spot() -> Option<(f64, f64)> {
    #[cfg(target_os = "linux")]
    return SPOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
    #[cfg(windows)]
    return Some(crate::appwindow::windows::cursor());
    #[cfg(not(any(windows, target_os = "linux")))]
    None
}

#[cfg(test)]
thread_local! {
    /// As últimas portas pedidas para uma referência de outro computador.
    pub static WAYS: std::cell::RefCell<Vec<Door>> = Default::default();
}

/// As portas de uma referência levada pelo rato de outro computador; vazio, acabou.
pub fn ways(doors: Vec<Door>) {
    #[cfg(test)]
    WAYS.set(doors);
    #[cfg(all(windows, not(test)))]
    crate::appwindow::windows::portal::ways(doors);
    #[cfg(not(any(windows, test)))]
    drop(doors);
}

#[cfg(test)]
thread_local! {
    /// O sistema confirma um arrasto de ficheiros.
    pub static DRAGGING: std::cell::Cell<bool> = Default::default();
}

/// O sistema vê agora um arrasto de ficheiros em curso.
pub fn dragging() -> bool {
    #[cfg(test)]
    return DRAGGING.get();
    #[cfg(all(target_os = "linux", not(test)))]
    return gnome::file_drag();
    #[cfg(all(windows, not(test)))]
    return crate::appwindow::windows::portal::files();
    #[cfg(not(any(windows, target_os = "linux", test)))]
    false
}

pub fn tell(doors: Vec<Door>) {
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
    fn one_door_per_side_of_each_screen_in_a_stable_order() {
        let screen = |x| Some(Area { x, y: 0.0, width: 100.0, height: 50.0 });
        let door = |side, name: &str, on| Door { side, name: name.into(), on };
        let (left, right, far) = (door(Side::Left, "Cave", screen(0.0)), door(Side::Right, "Sala", screen(0.0)), door(Side::Left, "Sala", screen(100.0)));
        let doors = one_per_side(vec![right.clone(), far.clone(), left.clone(), door(Side::Right, "Outro", screen(0.0))]);
        assert_eq!(doors, [left, far.clone(), right]);
        // Quem entrou por esse lado fica com ele em todos os monitores.
        let back = door(Side::Left, "Origem", None);
        assert_eq!(one_per_side(vec![back.clone(), far]), [back]);
    }
}
