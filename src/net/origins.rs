//! Fila de cada origem antes do aperto de mão: uma só não ocupa os lugares de todas, e quem
//! chega a mais espera a sua vez em vez de ser recusado.
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::timeout;

/// Ligações da mesma origem a decorrer ao mesmo tempo; as seguintes esperam por estas.
const PER_ORIGIN: usize = 6;
/// Ligações da mesma origem, contando as que esperam. Um celular que religa todos os canais
/// de uma vez fica muito abaixo disto.
const IN_LINE: usize = 16;
/// Quanto se espera pela vez: o mesmo prazo do aperto de mão.
const WAIT: Duration = Duration::from_secs(8);

#[derive(Clone, Default)]
pub struct Origins(Arc<Mutex<HashMap<u128, Line>>>);

/// A fila de uma origem e quantos lá estão, com vez ou à espera.
struct Line {
    turns: Arc<Semaphore>,
    inside: usize,
}

/// Um lugar ocupado; larga-se sozinho.
pub struct Place {
    origins: Origins,
    origin: u128,
    turn: Option<OwnedSemaphorePermit>,
}

/// Em IPv6 conta a rede (/64): quem lá está muda de endereço quando quer.
fn origin(address: IpAddr) -> u128 {
    match address.to_canonical() {
        IpAddr::V4(v4) => u32::from(v4) as u128,
        IpAddr::V6(v6) => u128::from(v6) | u64::MAX as u128,
    }
}

impl Origins {
    /// Espera pela vez desta origem. `None` quando ela já tem gente demais na fila, ou a vez
    /// não chegou a tempo.
    pub async fn enter(&self, address: IpAddr) -> Option<Place> {
        let origin = origin(address);
        let turns = {
            let mut lines = self.0.lock().unwrap();
            let line = lines.entry(origin).or_insert_with(|| Line { turns: Arc::new(Semaphore::new(PER_ORIGIN)), inside: 0 });
            if line.inside >= IN_LINE {
                return None;
            }
            line.inside += 1;
            line.turns.clone()
        };
        let mut place = Place { origins: self.clone(), origin, turn: None };
        place.turn = Some(timeout(WAIT, turns.acquire_owned()).await.ok()?.ok()?);
        Some(place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut lines = self.origins.0.lock().unwrap();
        self.turn = None;
        if let Some(line) = lines.get_mut(&self.origin) {
            line.inside -= 1;
            if line.inside == 0 {
                lines.remove(&self.origin);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn enter_all(origins: &Origins, address: &str, count: usize) -> Vec<Place> {
        let mut held = vec![];
        for _ in 0..count {
            held.push(origins.enter(address.parse().unwrap()).await.unwrap());
        }
        held
    }

    #[tokio::test(start_paused = true)]
    async fn one_origin_waits_for_itself_and_leaves_room_for_the_others() {
        let origins = Origins::default();
        let noisy: IpAddr = "192.168.1.9".parse().unwrap();
        let mut held = enter_all(&origins, "192.168.1.9", PER_ORIGIN).await;
        assert!(origins.enter("192.168.1.10".parse().unwrap()).await.is_some());
        let arrive = || {
            let origins = origins.clone();
            tokio::spawn(async move { origins.enter(noisy).await })
        };
        // A seguinte espera; entra quando uma das primeiras acaba.
        let next = arrive();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!next.is_finished());
        held.pop();
        held.push(next.await.unwrap().unwrap());
        // Sem vez dentro do prazo, desiste.
        assert!(origins.enter(noisy).await.is_none());
        // A fila tem fim: quem passa dele sai logo, sem esperar.
        let line: Vec<_> = (PER_ORIGIN..IN_LINE).map(|_| arrive()).collect();
        tokio::task::yield_now().await;
        let before = tokio::time::Instant::now();
        assert!(origins.enter(noisy).await.is_none());
        assert_eq!(before.elapsed(), Duration::ZERO);
        drop(held);
        for waiter in line {
            assert!(waiter.await.unwrap().is_some());
        }
        assert!(origins.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_whole_ipv6_network_is_one_origin() {
        let origins = Origins::default();
        let held = enter_all(&origins, "2001:db8::7", PER_ORIGIN).await;
        assert_eq!(origins.0.lock().unwrap().len(), 1);
        let _other = enter_all(&origins, "2001:db8:0:1::1", 1).await;
        let _mapped = enter_all(&origins, "::ffff:192.168.1.9", 1).await;
        assert_eq!(origins.0.lock().unwrap().len(), 3);
        assert_eq!(origin("2001:db8::7".parse().unwrap()), origin("2001:db8::ffff".parse().unwrap()));
        assert_eq!(origin("::ffff:192.168.1.9".parse().unwrap()), origin("192.168.1.9".parse().unwrap()));
        drop(held);
    }
}
