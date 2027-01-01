//! Saber que o outro lado está vivo **agora**. Uma mensagem autêntica não chega: o agente podia guardá-las e
//! entregar uma de vez em quando, e a imagem «confirmada» ficava cada vez mais velha. Cada mensagem diz qual foi
//! a última recebida; conta a hora a que essa foi enviada daqui.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Guarda-se uma hora por cada intervalo destes: a lista fica curta, e o erro é sempre para mais velho.
const STEP: Duration = Duration::from_millis(50);

pub(super) struct Pulse {
    sent: VecDeque<(u64, Instant)>,
    heard: u64,
    proved: Instant,
}

impl Pulse {
    pub fn new(now: Instant) -> Self {
        Self { sent: VecDeque::new(), heard: 0, proved: now }
    }

    pub fn sent(&mut self, number: u64, now: Instant) {
        if self.sent.back().is_none_or(|(_, last)| now.duration_since(*last) >= STEP) {
            self.sent.push_back((number, now));
        }
    }

    /// O outro lado recebeu até `number`; `false` se não pode ser verdade.
    pub fn heard(&mut self, number: u64, last: u64) -> bool {
        if number < self.heard || number > last {
            return false;
        }
        self.heard = number;
        while let Some((_, at)) = self.sent.pop_front_if(|(one, _)| *one <= number) {
            self.proved = at;
        }
        true
    }

    /// Há quanto tempo não há prova de vida; ao princípio conta desde o começo da conversa.
    pub fn silence(&self, now: Instant) -> Duration {
        now.duration_since(self.proved)
    }

    /// O outro lado falou, no máximo, há este tempo. `None`: ainda não disse ter recebido nada.
    pub fn lag(&self, now: Instant) -> Option<Duration> {
        (self.heard > 0).then(|| self.silence(now))
    }
}
