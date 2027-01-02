//! O que está em HKLM e o pedido ao serviço; nos testes, a fingir.
use bindnet_uac::{Grant, PublicKey, Taken};

#[cfg(all(windows, not(test)))]
pub(super) fn granted(key: &PublicKey) -> Grant {
    crate::input::uac_granted(key)
}

#[cfg(all(windows, not(test)))]
pub(in crate::hub::uac) fn ask(key: PublicKey, what: Taken) {
    tokio::spawn(crate::input::uac_retire(key, what));
}

#[cfg(all(not(windows), not(test)))]
pub(super) fn granted(_: &PublicKey) -> Grant {
    Grant::default()
}

#[cfg(all(not(windows), not(test)))]
pub(in crate::hub::uac) fn ask(_: PublicKey, _: Taken) {}

// Nos testes: o que lá está; sem isto dito, quem está autorizado pode tudo.
#[cfg(test)]
thread_local! { pub static GRANTED: std::cell::Cell<Option<Grant>> = const { std::cell::Cell::new(None) }; }

#[cfg(test)]
pub(super) fn granted(key: &PublicKey) -> Grant {
    let all = || Grant { view: true, far: true, unlock: true, stopped: false };
    GRANTED.get().unwrap_or_else(|| if super::super::AUTHORIZED.with_borrow(|keys| keys.contains(key)) { all() } else { Grant::default() })
}

#[cfg(test)]
pub(in crate::hub::uac) fn ask(key: PublicKey, what: Taken) {
    super::super::RETIRED.with_borrow_mut(|(_, asked)| asked.push((key, what)));
}
