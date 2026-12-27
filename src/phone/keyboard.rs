//! O teclado no celular só existe enquanto se controla: com um ligado, o Android encolhe o
//! teclado do ecrã e quem tem o celular na mão não consegue escrever.
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdin};
use tokio::time::Instant;

use super::{adb, maps};
use crate::input::{Act, keys};

/// Quanto fica ligado depois do último gesto.
const REST: Duration = Duration::from_secs(20);

pub struct Keyboard<'a> {
    serial: &'a str,
    shell: Option<(Child, ChildStdin)>,
    rest: Instant,
}

/// Passar o rato por cima da janela ainda não é controlar.
fn controls(act: &Act) -> bool {
    !matches!(act, Act::Point(..) | Act::Text(_))
}

/// As de multimédia seguem com o rato, que está sempre ligado.
pub fn types(act: &Act) -> bool {
    matches!(act, Act::Key(code, _) if keys::consumer(*code).is_none())
}

impl<'a> Keyboard<'a> {
    pub fn new(serial: &'a str) -> Self {
        Keyboard { serial, shell: None, rest: Instant::now() }
    }

    /// Liga-o ao primeiro gesto, para estar pronto quando vierem as teclas.
    pub async fn wake(&mut self, act: &Act) -> Result<()> {
        if !controls(act) {
            return Ok(());
        }
        self.rest = Instant::now() + REST;
        if self.shell.is_none() {
            let mut shell = adb::on(self.serial, &["shell", "hid", "-"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn()?;
            let input = shell.stdin.take().context("sem entrada")?;
            self.shell = Some((shell, input));
            self.write(&maps::keyboard()).await?;
        }
        Ok(())
    }

    pub async fn write(&mut self, lines: &str) -> Result<()> {
        let (_, input) = self.shell.as_mut().context("teclado desligado")?;
        Ok(input.write_all(lines.as_bytes()).await?)
    }

    /// Acaba quando for altura de o desligar; sem ele ligado, nunca.
    pub async fn tired(&self) {
        match self.shell {
            Some(_) => tokio::time::sleep_until(self.rest).await,
            None => std::future::pending().await,
        }
    }

    pub fn unplug(&mut self) {
        self.shell = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_control_brings_the_keyboard() {
        assert!(controls(&Act::Motion(1.0, 0.0)) && controls(&Act::Key(30, true)));
        assert!(!controls(&Act::Point(0.5, 0.5)));
        assert!(types(&Act::Key(30, true)) && !types(&Act::Key(115, true)) && !types(&Act::Button(272, true)));
    }
}
