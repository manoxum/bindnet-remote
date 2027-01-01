//! Sem faixa nem referência (macOS), e a fingir nos ensaios, que não abrem janelas.
#[cfg(test)]
use std::path::PathBuf;

use super::{Given, Spot, Zone};
use crate::wire::frames::Side;

#[cfg(all(windows, test))]
pub mod catch;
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
    /// Atravessa por referência; as referências mostradas, os largares forçados e a pasta.
    pub static TAKES: std::cell::Cell<bool> = Default::default();
    pub static GHOSTS: std::cell::RefCell<Vec<(String, bool)>> = Default::default();
    /// Uma referência por computador: nos ensaios todos correm na mesma thread, cada um na sua tarefa.
    pub static LANDS: std::cell::RefCell<Vec<Land>> = Default::default();
    pub static SPOT: std::cell::RefCell<Spot> = Default::default();
    /// Arrastos retomados aqui que se disseram à porta como regresso.
    pub static RESUMED: std::cell::Cell<usize> = Default::default();
    pub static PREVIEWS: std::cell::Cell<u32> = Default::default();
    /// As bordas por onde se perguntou pelo botão.
    pub static ASKED: std::cell::RefCell<Vec<Side>> = Default::default();
}

#[cfg(test)]
type Land = (Option<tokio::task::Id>, tokio::sync::oneshot::Sender<Option<Spot>>);

pub fn can_take() -> bool {
    #[cfg(test)]
    return TAKES.get();
    #[cfg(not(test))]
    false
}

/// `None`: desistiu-se.
pub fn ghost(label: String, local: bool, _size: Option<(u16, u16)>) -> impl Future<Output = Option<Spot>> + Send + 'static {
    let (done, spot) = tokio::sync::oneshot::channel();
    #[cfg(test)]
    {
        GHOSTS.with_borrow_mut(|all| all.push((label, local)));
        let me = tokio::task::try_id();
        LANDS.with_borrow_mut(|all| {
            all.retain(|(id, _)| *id != me);
            all.push((me, done));
        });
    }
    #[cfg(not(test))]
    {
        let _ = (label, local, done);
    }
    async move { spot.await.ok().flatten() }
}

pub fn preview(_picture: crate::preview::Preview) {
    #[cfg(test)]
    PREVIEWS.set(PREVIEWS.get() + 1);
}

pub fn land() {
    #[cfg(test)]
    {
        // A do próprio computador; chamado pelo ensaio, que não é nenhum, a mais recente.
        let me = tokio::task::try_id();
        let done = LANDS.with_borrow_mut(|all| {
            let at = all.iter().rposition(|(id, _)| me.is_none() || *id == me)?;
            Some(all.remove(at).1)
        });
        if let Some(done) = done {
            let _ = done.send(Some(SPOT.with_borrow(Clone::clone)));
        }
    }
}

/// O gancho do rato do Windows chama-o; a fingir não há referência nele.
#[cfg(windows)]
pub fn hooked(_message: u32) {}

pub fn placed() -> Option<(i32, i32)> {
    None
}

pub fn returning() {}

pub fn resumed() {
    #[cfg(test)]
    RESUMED.set(RESUMED.get() + 1);
}

pub fn unghost() {
    #[cfg(test)]
    {
        let me = tokio::task::try_id();
        LANDS.with_borrow_mut(|all| all.retain(|(id, _)| *id != me));
    }
}

pub fn aim(_sides: impl IntoIterator<Item = Side>) {}

pub fn ask(_side: Side) {
    #[cfg(test)]
    ASKED.with_borrow_mut(|all| all.push(_side));
}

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
        let (accepts, carried, zone_take) = (zone.accepts, zone.carries && CARRIED.get(), zone.take);
        SHOWN.with_borrow_mut(|all| all.push(zone));
        let take = zone_take;
        match accepts.then(|| DROPPED.take()).filter(|paths: &Vec<PathBuf>| !paths.is_empty()) {
            Some(paths) if take => Given::Caught(paths),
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
