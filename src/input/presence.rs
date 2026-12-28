//! A pessoa sentada a este computador. O sistema diz há quanto tempo houve atividade, mas conta
//! também a que nós injetamos: comparam-se as duas horas.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc::UnboundedSender, watch};
use tokio::time::{Instant, sleep, sleep_until};

use super::Idle;

/// Só com vários a controlar. Com um, o rato é dos dois, como sempre foi, e nada se pergunta.
const EVERY: Duration = Duration::from_millis(100);
/// O relógio do sistema conta em milissegundos; o do Windows, de 16 em 16.
const SLACK: Duration = Duration::from_millis(if cfg!(windows) { 20 } else { 5 });
/// Um gesto nosso pode chegar ao ecrã depois de dado como feito; mais tarde do que isto, não é nosso.
const SURE: Duration = Duration::from_millis(40);
/// Na dúvida, os nossos gestos param este tempo: se ainda houver atividade, é da pessoa.
const PAUSE: Duration = Duration::from_millis(90);

#[derive(Default)]
pub struct Presence(Mutex<Times>);

#[derive(Default)]
struct Times {
    acting: bool,
    acted: Option<Instant>,
    paused: Option<Instant>,
}

impl Presence {
    pub(super) async fn begin(&self) {
        let paused = self.0.lock().unwrap().paused;
        if let Some(until) = paused {
            sleep_until(until).await;
        }
        self.0.lock().unwrap().acting = true;
    }

    pub(super) fn end(&self) {
        let mut times = self.0.lock().unwrap();
        (times.acting, times.acted, times.paused) = (false, Some(Instant::now()), None);
    }

    fn pause(&self, until: Instant) {
        self.0.lock().unwrap().paused = Some(until);
    }

    /// Quanto depois do nosso último gesto houve atividade; `None` se não foi depois.
    fn after_ours(&self, active: Instant) -> Option<Duration> {
        let times = self.0.lock().unwrap();
        match (times.acting, times.acted) {
            (true, _) => None,
            (false, Some(acted)) => active.checked_duration_since(acted),
            // Ainda não se mexeu em nada: conta tudo o que for recente.
            (false, None) => Some(SURE + SLACK),
        }
    }
}

/// Quem cá está a controlar, para saber se é preciso vigiar a pessoa sentada.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Watching {
    #[default]
    Nobody,
    One,
    Many,
}

/// Avisa enquanto a pessoa estiver a usar o rato ou o teclado, se `wanted`.
pub async fn watch_person(presence: Arc<Presence>, mut wanted: watch::Receiver<Watching>, here: UnboundedSender<()>) {
    let mut idle = Idle::default();
    // A atividade da leitura anterior.
    let mut seen: Option<Instant> = None;
    loop {
        if *wanted.borrow() == Watching::Nobody {
            seen = None;
        }
        let Ok(many) = wanted.wait_for(|who| *who != Watching::Nobody).await.map(|who| *who == Watching::Many) else { return };
        sleep(EVERY).await;
        let mut after = activity(&presence, &mut idle).await;
        // Com um só não se atrasa nenhum gesto dele: decide-se só pelo que é claro.
        if many && after.is_some_and(|(_, after)| after > SLACK && after <= SURE) {
            presence.pause(Instant::now() + PAUSE);
            sleep(PAUSE - Duration::from_millis(10)).await;
            after = activity(&presence, &mut idle).await;
        }
        let active = after.filter(|(_, after)| *after > SURE).map(|(at, _)| at);
        // Com um só, a pessoa tem de continuar a mexer: um gesto dele que chegou tarde fica igual.
        let sure = active.is_some_and(|at| many || seen.is_some_and(|before| at > before + SURE));
        seen = active;
        if sure && here.send(()).is_err() {
            return;
        }
    }
}

/// Quando foi a última atividade e quanto depois do nosso último gesto.
async fn activity(presence: &Presence, idle: &mut Idle) -> Option<(Instant, Duration)> {
    let asked = Instant::now();
    let quiet = idle.read().await?;
    // Já lá vai: quem mexeu parou.
    (quiet < EVERY * 2).then_some(())?;
    let at = asked.checked_sub(quiet)?;
    Some((at, presence.after_ours(at)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn our_own_gestures_are_not_the_person() {
        let presence = Presence::default();
        let start = Instant::now();
        presence.begin().await;
        assert_eq!(presence.after_ours(start), None, "a meio de um gesto não se sabe");
        presence.end();
        sleep(Duration::from_millis(50)).await;
        assert_eq!(presence.after_ours(start - SLACK), None);
        assert!(presence.after_ours(Instant::now()).is_some_and(|after| after > SURE));
        // Na dúvida, o gesto seguinte espera e a pausa não se repete.
        presence.pause(Instant::now() + PAUSE);
        let asked = Instant::now();
        presence.begin().await;
        assert_eq!(asked.elapsed(), PAUSE);
        presence.end();
        presence.begin().await;
        assert_eq!(asked.elapsed(), PAUSE);
    }
}
