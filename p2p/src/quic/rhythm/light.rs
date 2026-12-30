//! O compasso da imagem, dos ficheiros e dos serviços: em trânsito só o que a rede leva sem fazer
//! fila no router, porque é nessa fila que os gestos ficavam presos.
//!
//! O BBR da biblioteca, que aqui esteve, conta um pacote por cada confirmação e nunca esquece o
//! máximo: duas confirmações coladas bastavam para encher o router até ao fim da ligação. Aqui
//! mede-se a própria fila: quanto demora um pacote além do que demora com a rede vazia. As perdas
//! só contam acima de um terço, senão no Wi-Fi encolhia sem razão.
use std::time::{Duration, Instant};

use super::base::{Base, Round};

mod plug;

/// Para começar, em pacotes: uma imagem média.
const START: u64 = 32;
const LEAST: u64 = 4;
const MOST: u64 = 16 << 20;
/// Fila que se aceita: um quarto do percurso, dentro disto.
const TARGET: (Duration, Duration) = (Duration::from_millis(2), Duration::from_millis(4));
/// Com menos pacotes do que isto numa volta não se tira conclusão nenhuma.
const ENOUGH: u32 = 4;
/// Cortes seguidos sem a fila descer: não é nossa.
const CUTS: u8 = 4;
/// Uma demora destas de repente é o rádio que parou, não fila nossa: só conta se a volta seguinte
/// também a vir. Sem isto cada paragem cortava a janela e a imagem demorava a recuperar.
const STALL: Duration = Duration::from_millis(30);

#[derive(Clone)]
pub struct Light {
    window: u64,
    mtu: u64,
    /// Ainda não se viu fila nenhuma: cresce a dobrar.
    opening: bool,
    round: Round,
    /// Confirmado neste pacote de confirmações, e a demora habitual.
    batch: u64,
    usual: Duration,
    base: Base,
    /// Voltas seguidas a crescer sem ver fila.
    steps: u32,
    /// O primeiro de uma série de cortes: a demora e a janela de então, e quantos já foram.
    cutting: Option<(Duration, u64, u8)>,
    /// A janela a repor depois de esvaziar a rede para a medir.
    emptied: Option<u64>,
    /// A volta anterior viu uma demora de paragem.
    stalled: bool,
}

impl Light {
    pub fn new(now: Instant, mtu: u16) -> Light {
        let mtu = u64::from(mtu);
        let window = START * mtu;
        let (round, base) = (Round::new(now), Base::new(now));
        Light { window, mtu, opening: true, round, batch: 0, usual: Duration::ZERO, base, steps: 0, cutting: None, emptied: None, stalled: false }
    }

    pub(super) fn acked(&mut self, now: Instant, sent: Instant, bytes: u64, usual: Duration) {
        self.batch += bytes;
        self.usual = usual;
        self.round.acked += bytes;
        // O que saiu antes da última mudança ainda não diz nada sobre ela.
        if sent >= self.round.since {
            let took = now.saturating_duration_since(sent);
            self.round.least = self.round.least.min(took);
            self.round.count += 1;
        }
    }

    pub(super) fn ended(&mut self, now: Instant, in_flight: u64) {
        let batch = std::mem::take(&mut self.batch);
        self.round.peak = self.round.peak.max(in_flight + batch);
        if self.opening && self.full() {
            self.resize(self.window + batch);
        }
        if self.round.count >= ENOUGH && now.saturating_duration_since(self.round.since) >= self.usual * 5 / 4 {
            self.turn(now);
            self.round = Round::new(now);
        }
    }

    /// Nesta volta a janela chegou a prender o envio.
    fn full(&self) -> bool {
        self.round.peak + 2 * self.mtu >= self.window
    }

    fn turn(&mut self, now: Instant) {
        let (least, full) = (self.round.least, self.full());
        let stale = self.base.learn(now, least);
        if let Some(before) = self.emptied.take() {
            return self.resize(before);
        }
        let base = self.base.get();
        let target = (base / 4).clamp(TARGET.0, TARGET.1);
        // A que nunca escoa numa volta inteira: a variação do rádio não conta como fila.
        let queue = least - base;
        if queue <= STALL {
            self.stalled = false;
        } else if !std::mem::replace(&mut self.stalled, true) {
            return;
        }
        // Numa má ligação perde-se 20 % ao acaso: cortar aí deixava a imagem a 13 por segundo.
        if self.round.lost * 3 > self.round.acked + self.round.lost {
            self.opening = false;
            self.resize(self.window * 3 / 4);
        } else if queue > target {
            self.opening = false;
            if full {
                self.cut(now, least, base + target / 2);
            }
        } else {
            self.cutting = None;
            if full && !self.opening {
                self.grow(queue, target, base);
            }
            if full && stale {
                self.emptied = Some(self.window);
                self.resize(self.window / 2);
            }
        }
    }

    /// Um passo que, com a rede já cheia, só faz a fila que falta para o aceite; dobra enquanto não se
    /// vê fila nenhuma.
    fn grow(&mut self, queue: Duration, target: Duration, base: Duration) {
        self.steps = if queue * 4 < target { self.steps + 1 } else { 0 };
        let share = (target - queue).as_secs_f64() / base.as_secs_f64().max(1e-6) * f64::from(1u32 << self.steps.min(8));
        self.resize(self.window + ((self.window as f64 * share.min(0.5)) as u64).max(self.mtu));
    }

    /// Fica em trânsito o que a rede leva em `wanted`.
    fn cut(&mut self, now: Instant, least: Duration, wanted: Duration) {
        let (first, window, cuts) = self.cutting.unwrap_or((least, self.window, 0));
        if cuts >= CUTS && least * 10 > first * 9 {
            // Já se encolheu e a demora é a mesma: é de outro aparelho, ou o percurso mudou.
            self.base = Base::new(now);
            self.base.learn(now, least);
            self.cutting = None;
            return self.resize(window);
        }
        (self.steps, self.cutting) = (0, Some((first, window, cuts + 1)));
        let share = (wanted.as_secs_f64() / least.as_secs_f64()).clamp(0.5, 1.0);
        self.resize((self.window.min(self.round.peak) as f64 * share) as u64);
    }

    fn resize(&mut self, window: u64) {
        self.window = window.clamp(LEAST * self.mtu, MOST);
    }
}
