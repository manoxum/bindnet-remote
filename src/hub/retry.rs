//! «Retomar»: o GNOME parou a partilha, a autorização saiu ou a pergunta foi recusada. Nada disto volta
//! sozinho, porque foi escolha de alguém; volta com este pedido, sem mexer nos acordos.
use super::{Hub, Problems};

/// O nome do botão. Só as razões que o mandam carregar ficam à espera dele: o ecrã bloqueado volta
/// sozinho, e a um portal em falta não há o que pedir.
const BUTTON: &str = "«Retomar»";

impl Problems {
    /// Há o que retomar?
    pub(super) fn stopped(&self) -> bool {
        self.capture.contains(BUTTON) || self.host.contains(BUTTON)
    }

    /// O que impede de captar e de ser controlado; a mesma razão diz-se uma vez.
    pub(super) fn of_system(&self) -> String {
        match (self.capture.split_once(": "), self.host.split_once(": ")) {
            (Some((_, why)), Some((_, same))) if why == same => {
                format!("Este computador não controla os outros nem pode ser controlado: {why}")
            }
            _ => [self.capture.as_str(), self.host.as_str()].into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" "),
        }
    }
}

impl Hub {
    pub(super) fn retry(&mut self) {
        if !self.problems.stopped() {
            return;
        }
        if !std::mem::take(&mut self.problems.host).is_empty() {
            // A mesma vontade, dita outra vez: a sessão do sistema volta a abrir-se.
            self.wanted.send_modify(|_| {});
        }
        let capture = !std::mem::take(&mut self.problems.capture).is_empty();
        // Antes da captura: se a sessão vai perguntar, esta fica sem bordas até haver resposta.
        self.arrange();
        if capture {
            self.pilot.grab_again();
        }
        self.tell(true);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Event;
    use super::super::tests::computers;
    use super::*;
    use crate::input::Grab;

    #[test]
    fn the_same_reason_is_said_once() {
        let mut problems = Problems { capture: "Não capta: parada".into(), host: "Não é controlado: parada".into(), ..Problems::default() };
        assert_eq!(problems.of_system(), "Este computador não controla os outros nem pode ser controlado: parada");
        problems.host = "Não é controlado: outra".into();
        assert_eq!(problems.of_system(), "Não capta: parada Não é controlado: outra");
        problems.capture.clear();
        assert_eq!(problems.of_system(), "Não é controlado: outra");
        assert!(!problems.stopped(), "sem o que pedir, sem botão");
        problems.host = "Não é controlado: parada. Carregue em «Retomar».".into();
        assert!(problems.stopped());
        assert!(!Problems::default().stopped() && Problems::default().of_system().is_empty());
    }

    /// Pedir outra vez tem de bastar: as bordas de sempre, sozinhas, não acordam uma captura parada.
    #[tokio::test]
    async fn asking_again_wakes_the_capture_and_the_session() {
        let (mut a, _b) = computers(("send", "receive")).await;
        a.grabbed();
        let (told, heard) = tokio::sync::oneshot::channel();
        let _ = a.events.send(Event::Look(Box::new(move |hub: &mut Hub| {
            let mut wishes = hub.wanted.subscribe();
            wishes.borrow_and_update();
            (hub.problems.capture, hub.problems.host) = ("Não capta: «Retomar»".into(), "Não é controlado: «Retomar»".into());
            hub.retry();
            let _ = told.send((wishes.has_changed().unwrap(), hub.problems.stopped()));
        })));
        assert_eq!(heard.await.unwrap(), (true, false));
        let grabbed = a.grabbed();
        assert!(grabbed.contains(&Grab::Again), "{grabbed:?}");
    }
}
