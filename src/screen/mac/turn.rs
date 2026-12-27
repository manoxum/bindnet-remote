use std::sync::Mutex;

use tokio::sync::Notify;

/// A vez de codificar. Sem ela, só a imagem mais recente fica à espera: as anteriores nunca foram
/// codificadas, por isso nenhuma faz falta às seguintes.
pub struct Turn<T> {
    state: Mutex<(bool, Option<T>)>,
    taken: Notify,
}

impl<T> Default for Turn<T> {
    fn default() -> Turn<T> {
        Turn { state: Mutex::new((false, None)), taken: Notify::new() }
    }
}

impl<T> Turn<T> {
    /// Chegou uma imagem: devolve-a se for a vez dela.
    pub fn offer(&self, item: T) -> Option<T> {
        let mut state = self.state.lock().unwrap();
        if std::mem::take(&mut state.0) {
            return Some(item);
        }
        state.1 = Some(item);
        None
    }

    /// Há espaço para uma: devolve a que estava à espera ou deixa passar a próxima.
    pub fn open(&self) -> Option<T> {
        let mut state = self.state.lock().unwrap();
        let waiting = state.1.take();
        state.0 = waiting.is_none();
        waiting
    }

    /// A que passou já foi entregue ao codificador.
    pub fn taken(&self) {
        self.taken.notify_one();
    }

    pub async fn used(&self) {
        self.taken.notified().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_picture_waits_and_none_goes_twice() {
        let turn = Turn::default();
        assert_eq!((turn.offer(1), turn.offer(2)), (None, None));
        assert_eq!(turn.open(), Some(2), "o ecrã pode não voltar a mudar");
        assert_eq!(turn.offer(3), None, "a vez já foi gasta");
        assert_eq!(turn.open(), Some(3));
        assert_eq!(turn.open(), None);
        assert_eq!((turn.offer(4), turn.offer(5)), (Some(4), None));
    }
}
