//! O que a pessoa retirou aqui e o serviço do Windows ainda não tirou: vale já, e pede-se até ele o fazer.
use std::time::Duration;

use bindnet_uac::{Grant, Taken};
use serde::Deserialize;
use tokio::time::Instant;

/// O serviço não o tirou ainda: pede-se outra vez, e diz-se.
pub(super) const AGAIN: Duration = Duration::from_secs(3);

/// O que a pessoa retira de cada vez.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    View,
    Unlock,
    All,
}

impl Part {
    pub(super) fn taken(self) -> Taken {
        match self {
            Part::View => Taken::View,
            Part::Unlock => Taken::Unlock,
            Part::All => Taken::All,
        }
    }

    pub(super) fn without(self, mut grant: Grant) -> Grant {
        if self != Part::Unlock {
            (grant.view, grant.far) = (false, false);
        }
        if self != Part::View {
            (grant.unlock, grant.stopped) = (false, false);
        }
        grant
    }
}

/// Retirado aqui, e o serviço ainda não o confirmou.
#[derive(Clone, Copy, Default)]
pub struct Barred {
    /// Por ordem: ver e desbloquear.
    parts: [bool; 2],
    since: Option<Instant>,
    pub(super) asked: Option<Instant>,
}

impl Barred {
    pub(super) fn add(&mut self, part: Part) {
        match part {
            Part::All => self.parts = [true; 2],
            _ => self.parts[part as usize] = true,
        }
        self.since = self.since.or(Some(Instant::now()));
    }

    /// O que sobra, e o que ainda se tem de pedir ao serviço.
    pub(super) fn apply(&self, real: Grant) -> (Grant, Vec<Part>) {
        let parts: Vec<Part> = [Part::View, Part::Unlock].into_iter().filter(|part| self.parts[*part as usize]).collect();
        (parts.iter().fold(real, |grant, part| part.without(grant)), parts.into_iter().filter(|part| part.without(real) != real).collect())
    }

    pub(in crate::hub::uac) fn slow(&self) -> bool {
        self.since.is_some_and(|since| since.elapsed() >= AGAIN)
    }
}
