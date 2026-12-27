//! A placa «Bindnet» escolhida e ninguém para a tocar: o som sai neste computador até haver quem.
use super::super::{Hub, peer::Task};
use super::Sound;
use crate::sound::{aside, group};

impl Sound {
    /// Onde tocar se a placa «Bindnet» está em uso e nenhum destino dela está presente.
    pub(super) fn unheard(&self) -> Option<String> {
        let here = |id: &str| self.found.outputs.iter().any(|output| output.id == id && id != group::NAME);
        let heard = self.wanted.outputs.iter().any(|id| here(id)) || self.speakers.keys().any(|node| self.reaches(node));
        if !self.on() || heard {
            return None;
        }
        let first = || self.found.outputs.iter().map(|output| &output.id).find(|id| *id != group::NAME);
        Some(&self.before).filter(|id| here(id)).or_else(first).cloned()
    }
}

impl Hub {
    pub(super) fn keep_aside(&mut self) {
        let output = self.sound.unheard();
        if self.sound.aside.as_ref().map(|(open, _)| open) != output.as_ref() {
            self.sound.aside = output.map(|output| (output.clone(), Task::spawn(aside(self.dir.clone(), output))));
        }
    }
}
