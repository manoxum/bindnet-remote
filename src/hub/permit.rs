//! A sessão do sistema que deixa ver e usar este computador.
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;
use tokio::time::Instant;

use super::{Event, Hub};
use crate::input::Host;

/// Sem canais este tempo, quem controlava foi-se mesmo embora.
const LINGER: Duration = Duration::from_secs(60);

impl Hub {
    /// Abre a sessão do sistema só quando há quem a possa usar; da primeira vez abre logo
    /// que há acordo, para a pergunta aparecer a quem acabou de aceitar.
    pub fn wish_host(&mut self) {
        let mut guests = self.peers.values().filter(|peer| peer.node.controls_me() || peer.lent).peekable();
        let any = guests.peek().is_some();
        let (mut screen, mut connected) = (false, false);
        for peer in guests {
            screen |= peer.node.screen || peer.lent;
            connected |= peer.connected();
        }
        // Uma falha curta da rede não fecha a sessão: reabri-la leva segundos sem imagem nem rato.
        if connected {
            self.guest_at = Some(Instant::now());
        }
        connected |= self.guest_at.is_some_and(|at| at.elapsed() < LINGER);
        let wish = (any && (connected || !self.host.allowed(screen))).then_some(screen);
        self.wanted.send_if_modified(|now| std::mem::replace(now, wish) != wish);
    }
}

/// Uma recusa só volta a ser perguntada quando o que é preciso mudar.
pub async fn keep_host_open(host: Arc<Host>, mut wishes: watch::Receiver<Option<bool>>, events: UnboundedSender<Event>) {
    loop {
        let wish = *wishes.borrow_and_update();
        let (ready, problem) = match wish {
            None => {
                host.close();
                (false, String::new())
            }
            Some(screen) => match host.open(screen).await {
                Ok(()) => (true, String::new()),
                Err(problem) => (false, format!("Este computador não pode ser controlado: {problem:#}")),
            },
        };
        if events.send(Event::Host { ready, problem }).is_err() {
            return;
        }
        tokio::select! {
            changed = wishes.changed() => if changed.is_err() {
                return;
            },
            // A mesma vontade, outra vez: a sessão que o sistema tirou já se pode reabrir.
            () = reopening(&host, &events) => {}
        }
    }
}

/// Uma sessão que o sistema tira diz-se logo; volta quando se pode reabrir sem ninguém pedir.
#[cfg(target_os = "linux")]
async fn reopening(host: &Host, events: &UnboundedSender<Event>) {
    loop {
        let problem = format!("Este computador não pode ser controlado: {}", host.lost().await);
        let _ = events.send(Event::Host { ready: false, problem });
        if host.reopenable().await {
            return;
        }
    }
}

/// Só no Linux a sessão pode acabar sozinha.
#[cfg(not(target_os = "linux"))]
async fn reopening(_: &Host, _: &UnboundedSender<Event>) {
    std::future::pending().await
}
