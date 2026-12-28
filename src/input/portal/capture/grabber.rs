//! As barreiras da captura: as que levam o rato a outro nó e as que saltam para o monitor extra.
use std::num::NonZeroU32;

use anyhow::Result;
use ashpd::desktop::Session;
use ashpd::desktop::input_capture::{Activated, ActivatedBarrier, Barrier, InputCapture, ReleaseOptions, Zones};
use tokio::sync::mpsc::UnboundedSender;

use super::super::super::{Area, Input};
use super::super::layout::jumps::{self, Jump};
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
        if let Some(area) = Area::around(zones.regions().iter().map(|zone| Area {
            x: zone.x_offset() as f64,
            y: zone.y_offset() as f64,
            width: zone.width() as f64,
            height: zone.height() as f64,
        })) {
            let _ = inputs.send(Input::Screen(area));
        }
        self.portal.disable(&self.session, Default::default()).await?;
        let real: Vec<_> = zones.regions().iter().map(|zone| (zone.x_offset(), zone.y_offset(), zone.width() as i32, zone.height() as i32)).collect();
        // Um salto de um monitor que já não está ali não se arma.
        self.jumps = jumps::watch().borrow().values().flatten().filter(|jump| real.contains(&jump.from) && real.contains(&jump.to)).copied().collect();
        let barriers = barriers(&zones, edges, &self.jumps);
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

/// A linha da borda `side` de um ecrã, como o sistema a quer.
fn line((x, y, w, h): (i32, i32, i32, i32), side: Side) -> (i32, i32, i32, i32) {
    match side {
        Side::Left => (x, y, x, y + h - 1),
        Side::Right => (x + w, y, x + w, y + h - 1),
        Side::Top => (x, y, x + w - 1, y),
        Side::Bottom => (x, y + h, x + w - 1, y + h),
    }
}

/// Nas bordas dos nós, o resto da divisão do número por 4 diz a borda. Numa borda com salto
/// vale o salto.
fn barriers(zones: &Zones, edges: &Borders, jumps: &[Jump]) -> Vec<Barrier> {
    let number = |id: u32| NonZeroU32::new(id).expect("nunca é zero");
    let mut found: Vec<Barrier> = jumps.iter().enumerate().map(|(n, jump)| Barrier::new(number(JUMPS + n as u32), line(jump.from, jump.side))).collect();
    for (n, zone) in zones.regions().iter().enumerate() {
        let rect = (zone.x_offset(), zone.y_offset(), zone.width() as i32, zone.height() as i32);
        let middle = (f64::from(rect.0) + f64::from(rect.2) / 2.0, f64::from(rect.1) + f64::from(rect.3) / 2.0);
        for side in edges.at(middle.0, middle.1) {
            if !jumps.iter().any(|jump| jump.from == rect && jump.side == side) {
                found.push(Barrier::new(number((n as u32 + 1) * 4 + side as u32), line(rect, side)));
            }
        }
    }
    found
}
