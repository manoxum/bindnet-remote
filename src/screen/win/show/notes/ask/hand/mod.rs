//! Carregar e largar num pedido. O que conta é o momento de carregar: quem carregou cedo demais não respondeu, mesmo
//! que largue mais tarde.
use std::time::{Duration, Instant};

use bindnet_uac::{Key, view::Reply};

use super::{Ask, Phase};

pub mod keys;

/// Depois de mudar o que está à volta do clique, ou de outro clique. O ajudante espera 300 ms e desconta a idade que a
/// resposta possa ter: a ida e volta, e até um quarto de segundo entre dois sinais.
pub(super) const SETTLES: Duration = Duration::from_millis(700);
/// O que se junta às esperas de cada vez que lá não contou, e até quanto: a ligação é mais lenta do que se contava.
pub(super) const SLOWER: Duration = Duration::from_millis(400);
pub(super) const SLOWEST: Duration = Duration::from_millis(1200);
/// A tecla premida mais do que isto não é uma resposta; e a Esc, ao fim de três, sai da projeção.
const TAP: Duration = Duration::from_secs(1);

pub(super) struct Held {
    key: Key,
    id: usize,
    since: Instant,
    pub(super) counts: bool,
}

impl Ask {
    fn ready(&self, id: usize, now: Instant) -> bool {
        let apart = self.acted.is_none_or(|at| now.saturating_duration_since(at) >= SETTLES);
        self.holds_keys() && apart && self.painted.is_some() && self.shot.as_ref().is_some_and(|shot| shot.id == id)
    }

    /// Está quieto o que interessa; se não, a pessoa fica a saber porque não contou.
    fn quiet(&mut self, point: Option<(u16, u16)>, now: Instant) -> bool {
        self.moving = !self.still.since(point, now, SETTLES + self.slack);
        !self.moving
    }

    pub fn moving(&self) -> bool {
        self.moving
    }

    fn answer(&mut self, now: Instant) -> Option<u32> {
        let number = self.shot.as_ref()?.number;
        (self.acted, self.again, self.moving) = (Some(now), false, false);
        Some(number)
    }

    /// Carregou-se neste ponto da imagem.
    pub fn touch(&mut self, id: usize, point: (u16, u16), now: Instant) {
        self.touched = (!self.local && self.ready(id, now) && self.quiet(Some(point), now)).then_some(id);
    }

    /// E largou-se, no mesmo sítio.
    pub fn click(&mut self, id: usize, (x, y): (u16, u16), now: Instant) -> Option<Reply> {
        self.touched.take_if(|touched| *touched == id).filter(|_| !self.local && self.ready(id, now))?;
        Some(Reply::Click(self.answer(now)?, x, y))
    }

    /// As três teclas são do pedido.
    pub fn holds_keys(&self) -> bool {
        self.open() && !self.cramped && self.phase == Phase::Armed
    }

    /// Foi premida num pedido: o resto dela também não é do outro computador, mesmo que o pedido já tenha saído.
    pub fn owns(&self, key: Key) -> bool {
        self.keys.iter().any(|held| held.key == key)
    }

    /// `plain`: sem Ctrl, Shift, Alt ou Windows, que fazem dela outra coisa.
    pub fn key_down(&mut self, key: Key, plain: bool, now: Instant) {
        let Some(id) = self.shot.as_ref().map(|shot| shot.id) else { return };
        // Recusar nunca faz mal: a Esc não espera que a imagem assente.
        let counts = plain && self.ready(id, now) && (key == Key::Escape || !self.local && self.quiet(None, now));
        self.disown(key);
        self.keys.push(Held { key, id, since: now, counts });
    }

    /// A Esc mantida para sair.
    pub fn leaves(&self, key: Key, now: Instant) -> bool {
        key == Key::Escape && self.keys.iter().any(|held| held.key == key && now.saturating_duration_since(held.since) >= 3 * TAP)
    }

    pub fn key_up(&mut self, key: Key, plain: bool, now: Instant) -> Option<Reply> {
        let at = self.keys.iter().position(|held| held.key == key)?;
        let Held { id, since, counts, .. } = self.keys.remove(at);
        let taps = counts && plain && (key == Key::Escape || !self.local) && now.saturating_duration_since(since) < TAP && self.ready(id, now);
        taps.then(|| self.answer(now)).flatten().map(|number| Reply::Press(number, key))
    }

    pub(super) fn disown(&mut self, key: Key) {
        self.keys.retain(|held| held.key != key);
    }

    /// A janela perdeu o foco: o largar já não chega cá.
    pub fn let_go(&mut self) {
        self.keys.clear();
    }
}
