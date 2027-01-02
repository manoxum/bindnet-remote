//! Escrever o PIN no ecrã bloqueado: por que ordem, e como se sabe o que aconteceu. Quem toca no Windows é o `Stage`.
use std::time::Duration;

use super::{Outcome, Pin};

/// O ecrã de bloqueio demora a dar lugar ao campo. Por medir: ver «Por fases» em `lock-view.md`.
const SETTLE: Duration = Duration::from_millis(1500);
/// Quase sempre o PIN entra sozinho com o último algarismo; onde não entra, falta o Enter.
const CONFIRM: Duration = Duration::from_millis(900);
/// Passado isto sem abrir, não abriu.
const JUDGE: Duration = Duration::from_secs(8);
const STEP: Duration = Duration::from_millis(50);

pub trait Stage {
    /// Agora, com certeza: a sessão está bloqueada, o ecrã é o seguro, sem um UAC, e ninguém mexeu neste computador desde
    /// que o PIN chegou.
    fn waiting(&mut self) -> bool;
    /// Acorda o ecrã, para aparecer o campo.
    fn wake(&mut self) -> bool;
    /// Tudo de uma vez. `false`: não entrou nem um algarismo.
    fn write(&mut self, pin: &Pin) -> bool;
    fn confirm(&mut self);
    /// Com certeza.
    fn unlocked(&mut self) -> bool;
    /// Alguém mexeu neste computador desde que o PIN chegou.
    fn touched(&mut self) -> bool;
    fn rest(&mut self, time: Duration);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempted {
    pub outcome: Outcome,
    /// Abriu sem ninguém mexer cá: terá sido este PIN, ou a cara ou o dedo do dono. Só então não conta como falha.
    pub ours: bool,
}

/// `Untried` é sempre antes do primeiro algarismo: nesse caso a tentativa devolve-se.
pub fn attempt(stage: &mut impl Stage, pin: Pin) -> Attempted {
    let untried = Attempted { outcome: Outcome::Untried, ours: false };
    if !stage.waiting() || !stage.wake() {
        return untried;
    }
    for _ in 0..SETTLE.as_millis() / STEP.as_millis() {
        stage.rest(STEP);
        if !stage.waiting() {
            return untried;
        }
    }
    let wrote = stage.write(&pin);
    drop(pin);
    if !wrote {
        return untried;
    }
    let (mut passed, mut confirmed) = (Duration::ZERO, false);
    while passed < JUDGE {
        stage.rest(STEP);
        passed += STEP;
        if stage.unlocked() {
            return Attempted { outcome: Outcome::Opened, ours: !stage.touched() };
        }
        if !confirmed && passed >= CONFIRM {
            confirmed = true;
            if stage.waiting() {
                stage.confirm();
            }
        }
    }
    Attempted { outcome: Outcome::Wrong, ours: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um Windows a fingir. As horas são em milésimos desde que o PIN chegou.
    #[derive(Default)]
    struct Fake {
        now: u64,
        opens: Option<u64>,
        touched: Option<u64>,
        refuses: bool,
        did: Vec<(&'static str, u64)>,
    }

    impl Stage for Fake {
        fn waiting(&mut self) -> bool {
            !self.unlocked() && !self.touched()
        }
        fn wake(&mut self) -> bool {
            self.did.push(("acorda", self.now));
            true
        }
        fn write(&mut self, pin: &Pin) -> bool {
            assert_eq!(pin.digits(), b"2580");
            self.did.push(("escreve", self.now));
            !self.refuses
        }
        fn confirm(&mut self) {
            self.did.push(("confirma", self.now));
        }
        fn unlocked(&mut self) -> bool {
            self.opens.is_some_and(|at| self.now >= at)
        }
        fn touched(&mut self) -> bool {
            self.touched.is_some_and(|at| self.now >= at)
        }
        fn rest(&mut self, time: Duration) {
            self.now += time.as_millis() as u64;
        }
    }

    fn run(mut fake: Fake) -> (Outcome, bool, Vec<&'static str>) {
        let done = attempt(&mut fake, Pin::typed(b"2580").unwrap());
        (done.outcome, done.ours, fake.did.iter().map(|(what, _)| *what).collect())
    }

    #[test]
    fn it_wakes_waits_and_writes_once() {
        assert_eq!(run(Fake { opens: Some(2000), ..Fake::default() }), (Outcome::Opened, true, vec!["acorda", "escreve"]));
        assert_eq!(run(Fake { opens: Some(3500), ..Fake::default() }), (Outcome::Opened, true, vec!["acorda", "escreve", "confirma"]));
        assert_eq!(run(Fake::default()), (Outcome::Wrong, false, vec!["acorda", "escreve", "confirma"]));
    }

    #[test]
    fn nothing_is_written_once_someone_is_there_or_it_opened() {
        for fake in [Fake { touched: Some(0), ..Fake::default() }, Fake { opens: Some(0), ..Fake::default() }] {
            assert_eq!(run(fake), (Outcome::Untried, false, vec![]));
        }
        for fake in [Fake { touched: Some(1500), ..Fake::default() }, Fake { opens: Some(700), ..Fake::default() }] {
            assert_eq!(run(fake), (Outcome::Untried, false, vec!["acorda"]));
        }
        assert_eq!(run(Fake { refuses: true, ..Fake::default() }), (Outcome::Untried, false, vec!["acorda", "escreve"]));
    }

    #[test]
    fn someone_there_after_it_was_written_spends_the_attempt_and_resets_nothing() {
        let there = || Fake { touched: Some(1600), ..Fake::default() };
        assert_eq!(run(there()), (Outcome::Wrong, false, vec!["acorda", "escreve"]), "nem o Enter");
        assert_eq!(run(Fake { opens: Some(5000), ..there() }), (Outcome::Opened, false, vec!["acorda", "escreve"]));
    }
}
