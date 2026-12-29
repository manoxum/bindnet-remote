//! O destino de um arrasto entre computadores (fase 2): um arrasto de ficheiros começado pelo próprio
//! Bindnet com o botão injetado, para o programa que estiver debaixo do cursor os receber. Por agora
//! no Windows e no GNOME. No Windows há ainda o ensaio: `bindnet-remote drag-probe <relatório>`.
#[cfg(windows)]
mod explorer;
#[cfg(all(target_os = "linux", not(test)))]
mod linux;
#[cfg(windows)]
mod live;
#[cfg(windows)]
mod pointer;
#[cfg(windows)]
mod probe;
#[cfg(windows)]
mod source;

#[cfg(all(target_os = "linux", not(test)))]
pub use linux::prepare;
#[cfg(all(windows, not(test)))]
pub use live::{prepare, primary, still_over};
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
pub use other::prepare;
#[cfg(test)]
pub use other::still_over;
#[cfg(test)]
pub use other::{MOVED_AWAY, PREPARED, SLOW};
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
pub use other_checks::primary;
#[cfg(all(not(test), not(any(windows, target_os = "linux"))))]
pub use other_checks::still_over;
#[cfg(all(target_os = "linux", not(test)))]
pub use other_checks::{primary, still_over};

/// Fora do Windows: o botão principal é sempre o mesmo, e a origem confirma o ponteiro ao preparar.
#[cfg(not(all(windows, not(test))))]
mod other_checks {
    pub fn primary() -> u16 {
        crate::input::keys::LEFT_BUTTON
    }

    #[cfg(not(test))]
    pub fn still_over() -> bool {
        true
    }
}

/// Sem origem de arrasto (macOS) e nos ensaios, que não abrem janelas.
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
mod other {
    use std::path::PathBuf;

    #[cfg(test)]
    thread_local! {
        /// Os arrastos que se prepararam; quanto demora a preparar; o cursor saiu de cima da origem.
        pub static PREPARED: std::cell::RefCell<Vec<Vec<PathBuf>>> = Default::default();
        pub static SLOW: std::cell::Cell<u64> = Default::default();
        pub static MOVED_AWAY: std::cell::Cell<bool> = Default::default();
    }

    #[cfg(test)]
    pub fn still_over() -> bool {
        !MOVED_AWAY.get()
    }

    pub fn prepare(files: Vec<PathBuf>) -> impl Future<Output = bool> + Send + 'static {
        #[cfg(test)]
        PREPARED.with_borrow_mut(|all| all.push(files));
        #[cfg(not(test))]
        let _ = files;
        #[cfg(test)]
        let slow = std::time::Duration::from_millis(SLOW.get());
        async move {
            #[cfg(test)]
            tokio::time::sleep(slow).await;
            cfg!(test)
        }
    }
}

/// O subcomando de ensaio. `None`: não foi pedido, e o agente arranca como sempre.
pub fn command() -> Option<anyhow::Result<()>> {
    let mut given = std::env::args_os().skip(1);
    if given.next()? != "drag-probe" {
        return None;
    }
    let report = given.next().map(std::path::PathBuf::from);
    Some(run(report))
}

#[cfg(windows)]
fn run(report: Option<std::path::PathBuf>) -> anyhow::Result<()> {
    let report = report.ok_or_else(|| anyhow::anyhow!("falta o ficheiro do relatório: drag-probe <relatório>"))?;
    probe::run(&report)
}

#[cfg(not(windows))]
fn run(_: Option<std::path::PathBuf>) -> anyhow::Result<()> {
    anyhow::bail!("o ensaio do arrasto é só para o Windows")
}
