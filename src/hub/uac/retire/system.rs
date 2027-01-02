//! O que está autorizado em HKLM e o pedido ao serviço; nos testes, a fingir.
use bindnet_uac::PublicKey;

#[cfg(all(windows, not(test)))]
pub(super) fn listed(viewer: &PublicKey) -> Option<bool> {
    crate::input::uac_listed(viewer)
}

#[cfg(all(windows, not(test)))]
pub(super) fn ask(viewer: PublicKey) {
    tokio::spawn(crate::input::uac_retire(viewer));
}

#[cfg(all(not(windows), not(test)))]
pub(super) fn listed(_: &PublicKey) -> Option<bool> {
    Some(false)
}

#[cfg(all(not(windows), not(test)))]
pub(super) fn ask(_: PublicKey) {}

/// Nos testes: o que está autorizado (`None`: não se consegue ler) e o que se pediu para tirar.
#[cfg(test)]
thread_local! { pub static RETIRED: std::cell::RefCell<(Option<Vec<PublicKey>>, Vec<PublicKey>)> = const { std::cell::RefCell::new((Some(vec![]), vec![])) }; }

#[cfg(test)]
pub(super) fn listed(viewer: &PublicKey) -> Option<bool> {
    RETIRED.with_borrow(|(listed, _)| listed.as_ref().map(|all| all.contains(viewer)))
}

#[cfg(test)]
pub(super) fn ask(viewer: PublicKey) {
    RETIRED.with_borrow_mut(|(_, asked)| asked.push(viewer));
}
