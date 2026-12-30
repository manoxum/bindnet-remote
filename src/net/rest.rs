//! A pausa entre marcações: acaba antes se este computador mudar de rede ou se cair um canal.
use std::time::Duration;

use tokio::time::{Instant, sleep};

use crate::link::Set;

const LOOK: Duration = Duration::from_secs(1);

/// `true` se acordou antes do prazo: o que falhava pode agora passar.
pub async fn rest(pause: Duration, links: &Set, addresses: impl Fn() -> Vec<String>) -> bool {
    let (until, before, mut had) = (Instant::now() + pause, addresses(), links.links().len());
    while Instant::now() < until {
        sleep(LOOK.min(until - Instant::now())).await;
        let has = links.links().len();
        if has < had || addresses() != before {
            return true;
        }
        had = has;
    }
    false
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::link::{Link, Medium};

    /// A troca de caminho: cai o canal que havia, ou a placa muda de endereço, a meio de uma pausa
    /// comprida. Volta-se a marcar no segundo seguinte.
    #[tokio::test(start_paused = true)]
    async fn a_lost_link_or_a_new_network_ends_the_pause() {
        let links = Set::new(true);
        let link = Link::new(Medium { kind: "network", name: "Wi-Fi".into() }, "p".into(), "r".into(), true);
        assert!(links.add(link.clone()));
        let (start, long) = (Instant::now(), Duration::from_secs(600));
        let drop = async {
            sleep(Duration::from_millis(2500)).await;
            link.close();
        };
        let (woke, ()) = tokio::join!(rest(long, &links, Vec::new), drop);
        assert!(woke && start.elapsed() <= Duration::from_secs(3));
        let (start, seen) = (Instant::now(), Cell::new(0));
        let moved = || {
            seen.set(seen.get() + 1);
            vec![if seen.get() > 3 { "nova".to_string() } else { "antiga".to_string() }]
        };
        assert!(rest(long, &links, moved).await && start.elapsed() <= Duration::from_secs(3));
        assert!(!rest(Duration::from_secs(10), &links, Vec::new).await, "sem mudanças cumpre a pausa");
    }
}
