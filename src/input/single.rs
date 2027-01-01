//! Onde só o Linux cria monitores virtuais e arruma os ecrãs: o Windows e o macOS usam os
//! que têm, como o sistema os pôs.
use anyhow::{Result, bail};

/// Mudar a disposição no sistema só se faz no Linux; aqui a grelha acompanha a que existe.
pub async fn apply_layout(_: crate::ipc::Cells, _: Vec<crate::input::grid::Cell>, _: bool) -> Result<()> {
    Ok(())
}

pub struct Extension;

impl Extension {
    pub async fn open(_: &std::path::Path) -> Result<Extension> {
        bail!("o monitor extra só existe quando o computador principal é Linux")
    }

    #[cfg(windows)]
    pub async fn source(&self, _: u32, _: u32) -> Result<super::Source> {
        bail!("sem monitor extra")
    }
}
