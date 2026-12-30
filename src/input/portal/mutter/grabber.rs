//! As barreiras da captura direta. O Mutter numera-as; guarda-se o que cada número quer dizer.
use std::collections::HashMap;

use anyhow::Result;
use tokio::sync::mpsc::UnboundedSender;
use zbus::Proxy;
use zbus::zvariant::Value;

use super::super::super::Input;
use super::super::capture::barriers::{self, Target};
use super::super::layout::jumps::{self, Jump};
use crate::input::edge::borders::Borders;

pub struct Grabber {
    pub session: Proxy<'static>,
    /// Número da ativação em curso.
    active: Option<u32>,
    suspended: bool,
    late: bool,
    armed: Vec<(u32, Target)>,
    jumps: Vec<Jump>,
}

impl Grabber {
    pub fn new(session: Proxy<'static>) -> Grabber {
        Grabber { session, active: None, suspended: false, late: false, armed: vec![], jumps: vec![] }
    }

    /// Volta a pôr as barreiras; o Mutter só as aceita com a captura desligada.
    pub async fn arrange(&mut self, edges: &Borders, inputs: &UnboundedSender<Input>) -> Result<()> {
        self.late = waits(self.active, edges);
        if self.late {
            return Ok(());
        }
        self.disable().await;
        self.session.call::<_, _, ()>("ClearBarriers", &()).await?;
        self.armed.clear();
        let (serial, zones): (u32, Vec<(u32, u32, i32, i32)>) = self.session.call("GetZones", &()).await?;
        let real: Vec<_> = zones.into_iter().map(barriers::region).collect();
        if let Some(area) = barriers::around(&real) {
            let _ = inputs.send(Input::Screen(area));
        }
        self.jumps = barriers::current(&real, jumps::watch().borrow().values().flatten());
        for (target, line) in barriers::barriers(&real, edges, &self.jumps) {
            // A arrastar uma janela para esse lado, o rato não sai: o GNOME captava-o a meio.
            if matches!(target, Target::Node { side, .. } if crate::appwindow::linux::keeps(side)) {
                continue;
            }
            // A arrastar um ficheiro, só a porta leva o rato; o resto da borda é do sistema.
            let line = barriers::gated(target, line);
            // Entre dois ecrãs o sistema recusa; as outras ficam.
            if let Ok(id) = self.session.call::<_, _, u32>("AddBarrier", &(serial, line)).await {
                self.armed.push((id, target));
            }
        }
        self.enable(edges).await
    }

    /// Ficaram barreiras por pôr e o rato já voltou.
    pub fn owes(&self) -> bool {
        self.late && self.active.is_none()
    }

    async fn enable(&self, edges: &Borders) -> Result<()> {
        if !self.suspended && (!edges.is_empty() || !self.jumps.is_empty()) {
            self.session.call::<_, _, ()>("Enable", &()).await?;
        }
        Ok(())
    }

    /// Já desligada, o Mutter responde com um erro que não interessa.
    async fn disable(&self) {
        let _ = self.session.call::<_, _, ()>("Disable", &()).await;
    }

    pub async fn activated(&mut self, (barrier, activation, (x, y)): (u32, u32, (f64, f64)), inputs: &UnboundedSender<Input>) -> Result<()> {
        self.active = Some(activation);
        match self.armed.iter().find(|(id, _)| *id == barrier).map(|(_, target)| *target) {
            Some(Target::Node { side, .. }) => drop(inputs.send(Input::Activated { side, x, y })),
            // Larga-se logo, com o ponteiro já do outro lado.
            Some(Target::Jump(n)) => {
                let at = self.jumps.get(n).map(|jump| jump.arrival(x, y));
                self.release(at).await?;
            }
            // Uma barreira que já não conhecemos não pode ficar com o rato preso.
            None => self.release(None).await?,
        }
        Ok(())
    }

    /// O sistema acabou esta captura por sua conta?
    pub fn deactivated(&mut self, activation: u32) -> bool {
        let ours = self.active == Some(activation);
        if ours {
            self.active = None;
        }
        ours
    }

    pub async fn release(&mut self, at: Option<(f64, f64)>) -> Result<()> {
        if self.active.take().is_some() {
            let options: HashMap<&str, Value> = at.map(|at| ("cursor_position", Value::from(at))).into_iter().collect();
            // Se o rato ficou preso, recomeça-se: fechar a sessão solta-o.
            if let Err(problem) = self.session.call::<_, _, ()>("Release", &(options,)).await
                && !released_already(&problem.to_string())
            {
                return Err(problem.into());
            }
        }
        Ok(())
    }

    pub async fn suspend(&mut self, on: bool, edges: &Borders) -> Result<()> {
        if self.suspended == on {
            return Ok(());
        }
        self.suspended = on;
        if on {
            self.disable().await;
            Ok(())
        } else {
            self.enable(edges).await
        }
    }
}

/// Desligar a captura com o rato fora trazia-o a meio; só ficar sem borda nenhuma o faz já.
fn waits(active: Option<u32>, edges: &Borders) -> bool {
    active.is_some() && !edges.is_empty()
}

/// O sistema já tinha acabado a captura entretanto: não há nada preso.
fn released_already(problem: &str) -> bool {
    problem.contains("Capture not active")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_ended_capture_is_ignored_on_release_and_a_rearrange_waits() {
        let edges = Borders::from(vec![crate::wire::frames::Side::Right]);
        assert!(waits(Some(1), &edges) && !waits(None, &edges) && !waits(Some(1), &Borders::default()));
        assert!(released_already("org.freedesktop.DBus.Error.AccessDenied: Capture not active"));
        assert!(!released_already("org.freedesktop.DBus.Error.AccessDenied: Permission denied"));
        assert!(!released_already("org.freedesktop.DBus.Error.NoReply: timeout"));
    }
}
