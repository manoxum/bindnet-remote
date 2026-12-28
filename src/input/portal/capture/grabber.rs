//! As barreiras da captura: as que levam o rato a outro nó e as que saltam para o monitor extra.
use std::num::NonZeroU32;

use anyhow::Result;
use ashpd::desktop::Session;
use ashpd::desktop::input_capture::{Activated, ActivatedBarrier, Barrier, InputCapture, ReleaseOptions};
use tokio::sync::mpsc::UnboundedSender;

use super::super::super::Input;
use super::super::layout::jumps::{self, Jump};
use super::barriers::{self, Target};
use crate::input::edge::borders::Borders;
use crate::wire::frames::Side;

const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];
/// Daqui para cima o número da barreira é o de um salto.
const JUMPS: u32 = 1000;

pub struct Grabber<'a> {
    portal: &'a InputCapture,
    pub session: Session<InputCapture>,
    active: Option<u32>,
    suspended: bool,
    jumps: Vec<Jump>,
}

impl<'a> Grabber<'a> {
    pub fn new(portal: &'a InputCapture, session: Session<InputCapture>) -> Grabber<'a> {
        Grabber { portal, session, active: None, suspended: false, jumps: vec![] }
    }

    /// O sistema deu a captura por acabada; diz se havia uma.
    pub fn forget(&mut self) -> bool {
        self.active.take().is_some()
    }

    /// Põe barreiras nas bordas exteriores; as que ficam entre dois ecrãs são recusadas pelo sistema.
    pub async fn arrange(&mut self, edges: &Borders, inputs: &UnboundedSender<Input>) -> Result<()> {
        let zones = self.portal.zones(&self.session, Default::default()).await?.response()?;
        let real: Vec<_> = zones.regions().iter().map(|zone| barriers::region((zone.width(), zone.height(), zone.x_offset(), zone.y_offset()))).collect();
        if let Some(area) = barriers::around(&real) {
            let _ = inputs.send(Input::Screen(area));
        }
        self.portal.disable(&self.session, Default::default()).await?;
        self.jumps = barriers::current(&real, jumps::watch().borrow().values().flatten());
        let barriers: Vec<Barrier> =
            barriers::barriers(&real, edges, &self.jumps).into_iter().map(|(target, line)| Barrier::new(number(target), line)).collect();
        let armed = self.portal.set_pointer_barriers(&self.session, &barriers, zones.zone_set(), Default::default()).await?.response()?;
        if !self.jumps.is_empty() {
            eprintln!("salto do ponteiro para o monitor extra: {:?}; barreiras recusadas: {:?}", self.jumps, armed.failed_barriers());
        }
        if self.wanted(edges) && !self.suspended {
            self.portal.enable(&self.session, Default::default()).await?;
        }
        Ok(())
    }

    fn wanted(&self, edges: &Borders) -> bool {
        !edges.is_empty() || !self.jumps.is_empty()
    }

    pub async fn activated(&mut self, signal: Activated, inputs: &UnboundedSender<Input>) -> Result<()> {
        let Some(ActivatedBarrier::Barrier(id)) = signal.barrier_id() else { return Ok(()) };
        self.active = signal.activation_id();
        let (x, y) = signal.cursor_position().unwrap_or_default();
        let (id, x, y) = (id.get(), f64::from(x), f64::from(y));
        if id >= JUMPS {
            // Larga-se logo, com o ponteiro já do outro lado.
            let at = self.jumps.get((id - JUMPS) as usize).map(|jump| jump.arrival(x, y));
            return self.release(at).await;
        }
        let _ = inputs.send(Input::Activated { side: SIDES[id as usize % 4], x, y });
        Ok(())
    }

    pub async fn release(&mut self, at: Option<(f64, f64)>) -> Result<()> {
        if let Some(id) = self.active.take() {
            self.portal.release(&self.session, ReleaseOptions::default().set_activation_id(id).set_cursor_position(at)).await?;
        }
        Ok(())
    }

    pub async fn suspend(&mut self, on: bool, edges: &Borders) -> Result<()> {
        if self.suspended == on {
            return Ok(());
        }
        self.suspended = on;
        if on {
            self.portal.disable(&self.session, Default::default()).await?;
        } else if self.wanted(edges) {
            self.portal.enable(&self.session, Default::default()).await?;
        }
        Ok(())
    }
}

/// Nas bordas dos nós, o resto da divisão do número por 4 diz a borda.
fn number(target: Target) -> NonZeroU32 {
    let id = match target {
        Target::Jump(n) => JUMPS + n as u32,
        Target::Node { zone, side } => (zone as u32 + 1) * 4 + side as u32,
    };
    NonZeroU32::new(id).expect("nunca é zero")
}
