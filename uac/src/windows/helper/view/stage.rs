//! O ecrã seguro verdadeiro: capta o pedido e carrega nele.
use std::time::{Duration, Instant};

use bindnet_uac::Refused;
use bindnet_uac::view::{Act, Look, Prompt, Stage};

use crate::windows::inject;
use crate::windows::observe::{Place, Target, asks, owns};

/// Ver de quem são os programas custa uns milésimos: enquanto só se olha, chega duas vezes por segundo. Antes de
/// carregar pergunta-se sempre.
const RECHECK: Duration = Duration::from_millis(500);

pub struct Screen<'a> {
    target: &'a Target,
    session: u32,
    /// Onde estava o pedido na última captura.
    place: Place,
    checked: Option<Instant>,
}

impl<'a> Screen<'a> {
    pub fn new(target: &'a Target, session: u32) -> Self {
        Self { target, session, place: Place::default(), checked: None }
    }
}

impl Stage for Screen<'_> {
    fn look(&mut self) -> Result<Option<Look>, Refused> {
        // Mudou o que o Windows pede com o pedido aberto: a imagem para.
        if self.checked.is_none_or(|at| at.elapsed() >= RECHECK) {
            if !asks(self.session).only_confirms() {
                return Err(Refused::Mode);
            }
            self.checked = Some(Instant::now());
        }
        let Some((look, place)) = self.target.look() else { return Ok(None) };
        self.place = place;
        Ok(Some(look))
    }

    /// A última conferência e o clique vêm um a seguir ao outro. Fica um instante em que o Windows pode mudar; a
    /// secretária segura só recebe cliques dela própria, e o pedido seguinte demora a aparecer.
    fn act(&mut self, prompt: Prompt, act: &Act) -> bool {
        let still = || asks(self.session).only_confirms() && self.target.still(prompt, self.place);
        match *act {
            Act::Click(x, y) => {
                let (x, y) = (self.place.left + i32::from(x), self.place.top + i32::from(y));
                owns(prompt, x, y) && still() && inject::click(x, y)
            }
            Act::Press(key) => still() && inject::press(key),
            _ => false,
        }
    }
}
