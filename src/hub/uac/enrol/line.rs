//! O caminho até ao processo elevado que liga quem vê; nos testes, até quem o finge.
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;

use crate::hub::Task;

/// Ao processo elevado que liga quem vê, quando a pessoa o aprovar.
pub(super) fn enrol_open(patience: Duration, hear: impl Fn(Vec<u8>) + Send + Sync + 'static) -> (UnboundedSender<Vec<u8>>, Task) {
    let (send, waiting) = tokio::sync::mpsc::unbounded_channel();
    #[cfg(all(windows, not(test)))]
    return (send, Task::spawn(crate::input::uac_enrol_carry(patience, waiting, hear)));
    #[cfg(any(not(windows), test))]
    {
        _ = patience;
        #[cfg(test)]
        ELEVATED.set(Some((waiting, Box::new(hear))));
        #[cfg(not(test))]
        drop((waiting, hear));
        (send, Task::spawn(std::future::pending()))
    }
}

/// O que os testes fazem de processo elevado: o que lhe chega, e por onde responde.
#[cfg(test)]
type Elevated = (tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>, Box<dyn Fn(Vec<u8>)>);
#[cfg(test)]
thread_local! { pub static ELEVATED: std::cell::RefCell<Option<Elevated>> = const { std::cell::RefCell::new(None) }; }
