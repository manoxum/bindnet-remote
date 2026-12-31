//! O lado que recebe o arrasto: que lote é esperado, quando vale, e quando se deita fora. O lote e
//! o `CARRY` trazem o mesmo número: um lote cancelado nunca é arrastado no gesto seguinte.
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;

use tokio::time::{Instant, sleep};

use crate::clipboard::files::store;
use crate::hub::Hub;
use crate::input::Act;

/// Quanto se espera pelos ficheiros com o botão premido.
const LONGEST: Duration = Duration::from_secs(60);
/// Depois de largado, o programa de destino ainda pode estar a copiá-los.
const KEPT: Duration = Duration::from_secs(600);
/// Lotes cancelados de que se lembra, para os apagar se chegarem tarde.
const DEAD: usize = 8;

#[derive(Default)]
pub(super) struct Into {
    pub node: String,
    pub batch: u32,
    /// A pasta do lote (`None`: são os ficheiros daqui, não se apagam) e o que dele se arrasta.
    pub files: Option<(Option<PathBuf>, Vec<PathBuf>)>,
    /// Quando o nó disse que atravessou.
    pub wanted: Option<Instant>,
    /// A origem do arrasto está a preparar-se, ou o botão já está premido (e qual).
    pub preparing: bool,
    pub pressed: Option<u16>,
    /// É o arrasto que daqui saiu e voltou sem se largar.
    pub resumed: bool,
}

#[derive(Default)]
pub(super) struct Dead(VecDeque<u32>);

impl Dead {
    pub fn add(&mut self, batch: u32) {
        self.0.truncate(DEAD - 1);
        self.0.push_front(batch);
    }

    pub fn has(&self, batch: u32) -> bool {
        self.0.contains(&batch)
    }
}

/// Apaga o lote agora ou, já largado, quando o destino tiver tido tempo de o copiar.
pub(super) fn discard(root: Option<PathBuf>, used: bool) {
    let Some(root) = root else { return };
    if !used {
        return store::remove(root);
    }
    tokio::spawn(async move {
        sleep(KEPT).await;
        store::remove(root);
    });
}

impl Hub {
    pub(super) fn may_carry(&self, node: &str) -> bool {
        let agreed = self.peers.get(node).is_some_and(|peer| peer.node.drives_me() && peer.node.clipboard_files && !peer.node.mobile);
        agreed && self.ready && self.admits(node) && !self.room.crowded()
    }

    pub(super) fn landing(&mut self, node: &str, batch: u32) -> &mut Into {
        if self.carry.into.as_ref().is_none_or(|into| into.node != node || into.batch != batch) {
            self.cancel_any_landing();
        }
        self.carry.into.get_or_insert_with(|| Into { node: node.into(), batch, ..Into::default() })
    }

    pub(in crate::hub) fn carry_in(&mut self, node: &str, data: &[u8]) {
        if !self.peers.get(node).is_some_and(|peer| peer.node.controls_me()) {
            return;
        }
        let Some((&start, batch)) = data.split_first().and_then(|(start, batch)| Some((start, u32::from_be_bytes(batch.try_into().ok()?)))) else { return };
        if start != 0 && self.resume_here(node, batch) {
            return;
        }
        if start == 0 {
            self.carry.dead.add(batch);
            if self.carry.into.as_ref().is_some_and(|into| into.node == node && into.batch == batch) {
                self.cancel_any_landing();
            }
        } else if self.may_carry(node) && !self.carry.dead.has(batch) {
            self.landing(node, batch).wanted = Some(Instant::now());
            self.start_landing();
        }
    }

    /// Os ficheiros podem chegar antes ou depois de o rato atravessar.
    pub(in crate::hub) fn landed(&mut self, node: &str, batch: u32, files: Option<(PathBuf, Vec<PathBuf>)>) {
        let Some((root, tops)) = files else { return };
        if tops.is_empty() || !self.may_carry(node) || self.carry.dead.has(batch) {
            return discard(Some(root), false);
        }
        self.landing(node, batch).files = Some((Some(root), tops));
        self.start_landing();
    }

    /// O arrasto injetado foi apanhado outra vez para voltar a sair: solta-se o botão sem apagar nada.
    pub(super) fn end_landing_caught(&mut self) {
        let Some(into) = self.carry.into.take_if(|into| into.pressed.is_some()) else { return };
        if let Some(button) = into.pressed {
            let _ = self.acts.send(Act::Button(button, false));
        }
        if let Some((root, _)) = into.files {
            discard(root, true);
        }
    }

    /// `parked`: deita também fora ficheiros que ainda esperavam pelo rato.
    pub(in crate::hub) fn cancel_landing(&mut self, node: &str, parked: bool) {
        if self.carry.into.as_ref().is_some_and(|into| into.node == node && (parked || into.wanted.is_some())) {
            self.cancel_any_landing();
        }
    }

    /// O acordo mudou a meio: acaba já, dos dois lados.
    pub(super) fn recheck_carry(&mut self) {
        self.recheck_carry_out();
        self.recheck_offer();
        if self.carry.into.as_ref().is_some_and(|into| !self.may_carry(&into.node)) {
            self.cancel_any_landing();
        }
    }

    pub(in crate::hub) fn carry_tick(&mut self) {
        self.carry_out_tick();
        self.offer_tick();
        self.land_tick();
        let late = |into: &&Into| into.pressed.is_none() && into.wanted.is_some_and(|since| since.elapsed() > LONGEST);
        if self.carry.into.as_ref().filter(late).is_some() {
            eprintln!("atravessar o arrasto: os ficheiros não chegaram a tempo; nada foi largado");
            self.cancel_any_landing();
        }
    }
}
