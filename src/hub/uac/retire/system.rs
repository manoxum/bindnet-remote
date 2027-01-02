//! Se uma chave ainda está autorizada a alguma coisa em HKLM; nos testes, a fingir.
use bindnet_uac::PublicKey;
#[cfg(test)]
use bindnet_uac::Taken;

#[cfg(all(windows, not(test)))]
pub(super) fn listed(viewer: &PublicKey) -> Option<bool> {
    crate::input::uac_listed(viewer)
}

#[cfg(all(not(windows), not(test)))]
pub(super) fn listed(_: &PublicKey) -> Option<bool> {
    Some(false)
}

// Nos testes: o que está autorizado (`None`: não se consegue ler) e o que se pediu para tirar.
#[cfg(test)]
thread_local! { pub static RETIRED: std::cell::RefCell<(Option<Vec<PublicKey>>, Vec<(PublicKey, Taken)>)> = const { std::cell::RefCell::new((Some(vec![]), vec![])) }; }

#[cfg(test)]
pub(super) fn listed(viewer: &PublicKey) -> Option<bool> {
    RETIRED.with_borrow(|(listed, _)| listed.as_ref().map(|all| all.contains(viewer)))
}
