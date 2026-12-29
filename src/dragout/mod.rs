//! O destino de um arrasto entre computadores (fase 2): um arrasto de ficheiros começado pelo próprio
//! Bindnet com o botão injetado, para o programa que estiver debaixo do cursor os receber. Por agora
//! só o Windows, e só o ensaio o usa: `bindnet-remote drag-probe <relatório>`.
#[cfg(windows)]
mod explorer;
#[cfg(windows)]
mod pointer;
#[cfg(windows)]
mod probe;
#[cfg(windows)]
mod source;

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
