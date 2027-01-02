//! O ecrã seguro verdadeiro: capta o pedido e carrega nele.
use std::time::{Duration, Instant};

use bindnet_uac::view::{Act, Look, Prompt, Stage};
use bindnet_uac::{Key, PublicKey, Refused};

use crate::windows::observe::{Place, Target, asks, owns};
use crate::windows::{inject, registry};

/// Ver de quem são os programas custa uns milésimos: enquanto só se olha, chega duas vezes por segundo. Antes de
/// carregar pergunta-se sempre.
const RECHECK: Duration = Duration::from_millis(500);

pub struct Screen<'a> {
    target: &'a Target,
    session: u32,
    who: PublicKey,
    /// Onde estava o pedido na última captura.
    place: Place,
    checked: Option<Instant>,
}

impl<'a> Screen<'a> {
    pub fn new(target: &'a Target, session: u32, who: PublicKey) -> Self {
        Self { target, session, who, place: Place::default(), checked: None }
    }
}

impl Screen<'_> {
    fn may(&self) -> bool {
        asks(self.session).only_confirms() && registry::may_view(&self.who)
    }
}

impl Stage for Screen<'_> {
    fn look(&mut self) -> Result<Option<Look>, Refused> {
        // Mudou o que o Windows pede, ou retirou-se quem vê, com o pedido aberto: a imagem para.
        if self.checked.is_none_or(|at| at.elapsed() >= RECHECK) {
            if !self.may() {
                return Err(Refused::Mode);
            }
            self.checked = Some(Instant::now());
        }
        let Some((look, place)) = self.target.look() else { return Ok(None) };
        self.place = place;
        Ok(Some(look))
    }

    fn local(&mut self) -> bool {
        inject::local::touched()
    }

    /// A última conferência e o clique vêm um a seguir ao outro. Fica um instante em que o Windows pode mudar; a
    /// secretária segura só recebe cliques dela própria, e o pedido seguinte demora a aparecer.
    fn act(&mut self, prompt: Prompt, act: &Act) -> bool {
        let still = || self.may() && self.target.still(prompt, self.place) && (*act == Act::Press(Key::Escape) || !inject::local::touched());
        match *act {
            Act::Click(x, y) => {
                let (x, y) = (self.place.left + i32::from(x), self.place.top + i32::from(y));
                still() && owns(prompt, x, y) && inject::click(x, y)
            }
            Act::Press(key) => still() && inject::press(key),
            _ => false,
        }
    }
}
