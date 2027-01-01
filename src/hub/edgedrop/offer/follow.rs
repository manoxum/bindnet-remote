//! O que os gestos daqui fazem à oferta que este rato levou.
use crate::dropzone;
use crate::hub::Hub;
use crate::hub::edgedrop::note::note;
use crate::hub::edgedrop::out::Gesture;

impl Hub {
    pub(in crate::hub::edgedrop) fn offer_follows(&mut self, gesture: Gesture) {
        // Corre em cada movimento do rato: sem oferta, nada se copia.
        if self.carry.offer.is_none() {
            return;
        }
        let target = self.pilot.target();
        if self.follows_from_home(gesture) {
            return;
        }
        let Some(offer) = self.carry.offer.as_mut().filter(|offer| offer.carried && !offer.released) else { return };
        let there = offer.shown && target.as_ref() == Some(&offer.node);
        match gesture {
            Gesture::Released if there => {
                offer.released = true;
                dropzone::carrying(false);
                dropzone::released();
                note("largado no outro lado: à espera do pedido dos ficheiros");
            }
            Gesture::Released => {
                // Largado com o rato fora daqui: o sistema daqui não o viu e julgava-o premido.
                if target.is_some() {
                    dropzone::released();
                }
                self.give_up_offer("largado antes de a referência estar no outro lado");
            }
            Gesture::Cancelled => self.give_up_offer("cancelado com Escape"),
            // O rato voltou atrás, com o botão premido: a coisa volta com ele.
            Gesture::Other if offer.shown && target.is_none() => self.offer_home(),
            Gesture::Other if offer.shown && !there => {
                if !target.is_some_and(|node| self.offer_onwards(&node)) {
                    self.give_up_offer("o rato passou para um terceiro computador que não recebe este arrasto");
                }
            }
            Gesture::Other => {}
        }
    }
}
