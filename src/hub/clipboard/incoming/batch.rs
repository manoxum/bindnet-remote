//! Um lote a meio.
use std::collections::HashSet;
use std::path::PathBuf;

use super::{Inner, REFUSED};
use crate::appwindow::log::note_as;
use crate::clipboard::files::manifest::Entry;

pub(super) struct Batch {
    pub(super) id: u32,
    /// Largado na borda (ver `Clip::dropped`).
    pub(super) dropped: bool,
    pub(super) carried: bool,
    /// Ninguém o pediu, e quem o manda não controla este computador.
    pub(super) pushed: bool,
    pub(super) root: PathBuf,
    pub(super) entries: Vec<Entry>,
    /// Os ficheiros que faltam, pelo número na lista a começar em 1.
    pub(super) missing: HashSet<u32>,
}

impl Inner {
    pub(super) fn batch(&self, id: u32) -> Option<&Batch> {
        self.batches.iter().flatten().find(|now| now.id == id)
    }

    pub(super) fn slot(&mut self, id: u32) -> Option<&mut Option<Batch>> {
        self.batches.iter_mut().find(|slot| slot.as_ref().is_some_and(|now| now.id == id))
    }
}

/// Um lote largado numa porta deixa no registo o que aqui lhe aconteceu, só com textos fixos.
pub(super) fn refused(dropped: bool, why: &str) -> String {
    if dropped {
        note_as("largar na borda", &format!("envio recusado aqui: {why}"));
    }
    REFUSED.into()
}

pub(super) fn accepted(dropped: bool) {
    if dropped {
        note_as("largar na borda", "envio aceite aqui: a receber");
    }
}
