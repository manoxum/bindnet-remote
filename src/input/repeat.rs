//! Uma tecla mantida premida. O Linux e o Android repetem-na sozinhos; o Windows e o macOS só
//! repetem o que vem de um teclado verdadeiro, e aqui faz-se por eles.
use std::time::Duration;

use tokio::time::{Instant, sleep_until};

use super::{Act, keys};

const DELAY: Duration = Duration::from_millis(400);
const EACH: Duration = Duration::from_millis(33);

#[derive(Default)]
pub struct Repeat(Option<(u16, Instant)>);

/// Ctrl, Shift, Alt, Command/Windows e as teclas que prendem não se repetem.
fn repeats(code: u16) -> bool {
    ![keys::LEFT_CTRL, keys::RIGHT_CTRL, keys::LEFT_ALT, keys::RIGHT_ALT, 42, 54, 58, 69, 70, 125, 126].contains(&code)
}

impl Repeat {
    /// Vê passar o que se injeta. Se quem controla já repete a tecla, cada repetição dele
    /// adia a nossa, que nunca chega a sair.
    pub fn see(&mut self, act: &Act) {
        match *act {
            Act::Key(code, true) => self.0 = repeats(code).then(|| (code, Instant::now() + DELAY)),
            Act::Key(code, false) if self.0.is_some_and(|(held, _)| held == code) => self.0 = None,
            _ => {}
        }
    }

    /// Espera pela repetição seguinte; para sempre se não há nenhuma tecla premida.
    pub async fn next(&mut self) -> Act {
        let Some((code, at)) = self.0 else { return std::future::pending().await };
        sleep_until(at).await;
        self.0 = Some((code, Instant::now() + EACH));
        Act::Key(code, true)
    }
}

#[cfg(test)]
mod tests {
    use tokio::time::timeout;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn repeats_until_released() {
        let mut repeat = Repeat::default();
        let short = Duration::from_millis(300);
        repeat.see(&Act::Key(14, true));
        assert!(timeout(short, repeat.next()).await.is_err(), "ainda é só um toque");
        assert_eq!(timeout(short, repeat.next()).await, Ok(Act::Key(14, true)));
        assert_eq!(timeout(Duration::from_millis(40), repeat.next()).await, Ok(Act::Key(14, true)));
        repeat.see(&Act::Motion(1.0, 0.0));
        repeat.see(&Act::Key(14, false));
        assert!(timeout(Duration::from_secs(5), repeat.next()).await.is_err());
        repeat.see(&Act::Key(42, true));
        assert!(timeout(Duration::from_secs(5), repeat.next()).await.is_err(), "o Shift não se repete");
    }

    #[tokio::test(start_paused = true)]
    async fn who_repeats_already_is_left_alone() {
        let mut repeat = Repeat::default();
        for _ in 0..50 {
            repeat.see(&Act::Key(30, true));
            assert!(timeout(EACH, repeat.next()).await.is_err());
        }
    }
}
