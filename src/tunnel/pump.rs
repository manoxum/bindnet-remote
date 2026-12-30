use std::sync::Arc;
use std::time::Duration;

use tokio::task::yield_now;
use tokio::time::{Instant, sleep};

use super::flows::Tunnel;
use super::state::State;
use crate::bulk::Pace;
use crate::link::{Link, Route};
use crate::wire::frames::{TUNNEL_DATA, TUNNEL_RESET};

/// Com dados à espera de vez, de quanto em quanto se volta a olhar.
const TICK: Duration = Duration::from_millis(2);
/// Só confirmações por chegar: basta para notar um canal caído.
const WATCH: Duration = Duration::from_millis(50);
/// Com ligações abertas e nada por enviar, quanto se demora no máximo a olhar para os canais.
const IDLE: Duration = Duration::from_millis(500);
/// Num canal vivo a confirmação pode ter vindo por outro que caiu.
const RESEND: Duration = Duration::from_secs(6);
/// Sem canal nenhum durante este tempo, as ligações acabam.
const PATIENCE: Duration = Duration::from_secs(45);
/// O mesmo quando há outro caminho para onde passar, contando também um canal calado.
const IMPATIENCE: Duration = Duration::from_secs(8);

impl Tunnel {
    /// Reparte o que há para enviar pelos canais. Acaba quando a tarefa é largada.
    pub async fn pump(self: Arc<Self>) {
        let mut connected = Instant::now();
        loop {
            let taken = self.control.lock().unwrap().as_ref().and_then(|control| control.taken_or_playing());
            let routes = self.links.spare(taken.as_deref());
            let (carried, patience) = if self.elsewhere { (self.answers(), IMPATIENCE) } else { (!routes.is_empty(), PATIENCE) };
            if carried {
                connected = Instant::now();
            } else if connected.elapsed() > patience {
                self.give_up();
            }
            let (sent, pause) = {
                let mut state = self.state.lock().unwrap();
                state.recover(&routes);
                // Outro túnel recebeu e não coube: é deste que se larga.
                if let Some(heavy) = state.relieve()
                    && let Some(route) = routes.first()
                {
                    route.link.send_bulk(TUNNEL_RESET, heavy.to_be_bytes().to_vec());
                }
                (state.send(&routes), state.pause())
            };
            if sent {
                // Um segmento de cada vez: este fio também leva os gestos, e podem estar à espera.
                yield_now().await;
                continue;
            }
            match pause {
                Some(pause) => tokio::select! {
                    _ = self.wake.notified() => {}
                    _ = sleep(pause) => {}
                },
                // Nada a enviar, mas alguém pode estar à espera de uma resposta que já não vem.
                None if self.elsewhere && self.in_use() => tokio::select! {
                    _ = self.wake.notified() => {}
                    _ = sleep(IDLE) => {}
                },
                None => {
                    self.wake.notified().await;
                    connected = Instant::now();
                }
            }
        }
    }

    fn give_up(&self) {
        let mut state = self.state.lock().unwrap();
        let all: Vec<u32> = state.flows.keys().copied().collect();
        all.into_iter().for_each(|id| drop(state.end(id)));
    }
}

impl State {
    /// Volta a pôr na fila o que ia por canais caídos ou calados.
    fn recover(&mut self, routes: &[Route]) {
        self.paces.retain(|(link, _)| link.alive());
        let elsewhere = |link: &Arc<Link>| routes.iter().any(|route| !Arc::ptr_eq(&route.link, link));
        for flow in self.flows.values_mut() {
            flow.out.lose(|flight| !flight.link.alive() || (flight.link.stale() && elsewhere(&flight.link)) || flight.sent.elapsed() > RESEND);
        }
    }

    /// Envia um segmento pelo primeiro canal com folga; `false` se nada pode sair agora.
    fn send(&mut self, routes: &[Route]) -> bool {
        for Route { link, shared } in routes {
            let flying = self.flows.values().flat_map(|flow| flow.out.flying.values());
            let in_flight = flying.filter(|flight| Arc::ptr_eq(&flight.link, link)).map(|flight| flight.segment.data.len()).sum();
            let at = self.paces.iter().position(|(known, _)| Arc::ptr_eq(known, link)).unwrap_or_else(|| {
                self.paces.push((link.clone(), Pace::on(link)));
                self.paces.len() - 1
            });
            let Some(size) = self.paces[at].1.next(*shared, in_flight) else { continue };
            let after = self.flows.range(self.turn.wrapping_add(1)..).chain(self.flows.iter());
            let Some(id) = after.filter(|(_, flow)| flow.out.ready()).map(|(id, _)| *id).next() else { break };
            self.turn = id;
            if let Some(frame) = self.flows.get_mut(&id).and_then(|flow| flow.out.take(id, size, link, *shared)) {
                link.send_bulk(TUNNEL_DATA, frame);
                return true;
            }
        }
        if let Some(route) = routes.first() {
            self.flows.iter_mut().filter_map(|(id, flow)| flow.out.probe(*id)).for_each(|frame| route.link.send_bulk(TUNNEL_DATA, frame));
        }
        false
    }

    /// Quanto esperar sem notícias; `None` se não há nada pendente.
    fn pause(&self) -> Option<Duration> {
        if self.flows.values().any(|flow| flow.out.ready()) {
            return Some(TICK);
        }
        self.flows.values().any(|flow| flow.out.waits() || !flow.out.flying.is_empty()).then_some(WATCH)
    }
}
