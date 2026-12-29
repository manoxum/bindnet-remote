//! Uma captura e uma codificação para todos os que veem o mesmo com a mesma qualidade: o que
//! custa é codificar, e assim não cresce com cada pessoa. Quem está sozinho fica como sem isto.
mod runner;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use tokio::sync::{Notify, mpsc::unbounded_channel, oneshot};
use tokio::task::AbortHandle;

use super::pace::Pace;
use super::{Media, Output, share};
use crate::input::Host;
use crate::wire::messages::ViewRequest;

/// O que duas pessoas têm de pedir igual para verem a mesma codificação.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    pub width: u32,
    pub fps: u32,
    pub rate: u32,
    pub pointer: bool,
}

/// Uma captura nova, que escreve no canal até ser largada.
type Source = Box<dyn Fn(Key, Output, Arc<Pace>) -> AbortHandle + Send + Sync>;

pub struct Casts {
    pub host: Arc<Host>,
    source: Source,
    live: Mutex<HashMap<Key, Weak<Cast>>>,
}

struct Seat {
    output: Output,
    /// O compasso de quem vê: uma imagem entregue conta até chegar à fila do canal dele.
    pace: Arc<Pace>,
    /// Chegou a meio: sem uma imagem completa não percebe as seguintes.
    fresh: bool,
    /// Largado quando a captura acaba, para quem está sentado o saber.
    _over: oneshot::Sender<()>,
}

struct Cast {
    seats: Mutex<Vec<Seat>>,
    joined: Notify,
    left: Notify,
}

impl Casts {
    pub fn new(host: Arc<Host>) -> Arc<Casts> {
        let shown = host.clone();
        let source = move |key: Key, output: Output, pace: Arc<Pace>| {
            let (host, request) = (shown.clone(), ViewRequest { width: key.width, fps: key.fps, pointer: key.pointer, ..ViewRequest::default() });
            tokio::spawn(async move { share(host, request, key.rate, output, pace, None).await }).abort_handle()
        };
        Casts::with(host, Box::new(source))
    }

    /// Uma captura que nunca mostra nada: os testes não tocam no ecrã de ninguém.
    #[cfg(test)]
    pub fn blank(host: Arc<Host>) -> Arc<Casts> {
        Casts::with(host, Box::new(|_, output: Output, _| tokio::spawn(async move { output.closed().await }).abort_handle()))
    }

    fn with(host: Arc<Host>, source: Source) -> Arc<Casts> {
        Arc::new(Casts { host, source, live: Mutex::default() })
    }

    /// Entrega o ecrã principal em `output` até ser largado; se a captura falhar, fecha-o.
    pub async fn watch(self: &Arc<Self>, request: ViewRequest, rate: u32, output: Output, pace: Arc<Pace>) {
        // Os mesmos limites da captura, para pedidos que dão no mesmo se encontrarem.
        let key = Key { width: request.width.clamp(320, 3840), fps: request.fps.clamp(5, 60), rate, pointer: request.pointer };
        let (over, ended) = oneshot::channel();
        let seat = self.join(key, output.clone(), pace, over);
        tokio::select! {
            _ = output.closed() => return,
            _ = ended => {}
        }
        // Quem recebe ainda lê o motivo e só depois vê que acabou.
        drop((seat, output));
        std::future::pending().await
    }

    fn join(self: &Arc<Self>, key: Key, output: Output, pace: Arc<Pace>, over: oneshot::Sender<()>) -> Leaver {
        let mut live = self.live.lock().unwrap();
        live.retain(|_, cast| cast.strong_count() > 0);
        let seat = Seat { output: output.clone(), pace, fresh: true, _over: over };
        if let Some(cast) = live.get(&key).and_then(Weak::upgrade) {
            // Uma que acabou de falhar ainda pode cá estar, já sem ninguém.
            let mut seats = cast.seats.lock().unwrap();
            if !seats.is_empty() {
                seats.push(seat);
                cast.joined.notify_one();
                drop(seats);
                return Leaver { cast, output };
            }
        }
        let cast = Arc::new(Cast { seats: Mutex::new(vec![seat]), joined: Notify::new(), left: Notify::new() });
        live.insert(key, Arc::downgrade(&cast));
        tokio::spawn(runner::run(self.clone(), key, cast.clone()));
        Leaver { cast, output }
    }

    fn open(&self, key: Key, cast: &Arc<Cast>) -> runner::Take {
        let ((output, media), cast) = (unbounded_channel(), Arc::downgrade(cast));
        let pace = Pace::shared(move || cast.upgrade().map(|cast| cast.paces()).unwrap_or_default());
        runner::Take { media, pace: pace.clone(), task: (self.source)(key, output, pace) }
    }
}

/// Sai da plateia quando é largado; o último apaga a luz.
struct Leaver {
    cast: Arc<Cast>,
    output: Output,
}

impl Drop for Leaver {
    fn drop(&mut self) {
        self.cast.seats.lock().unwrap().retain(|seat| !seat.output.same_channel(&self.output));
        self.cast.left.notify_one();
    }
}

impl Cast {
    fn paces(&self) -> Vec<Arc<Pace>> {
        self.seats.lock().unwrap().iter().map(|seat| seat.pace.clone()).collect()
    }

    fn empty(&self) -> bool {
        self.seats.lock().unwrap().is_empty()
    }

    /// A quem já percebe as imagens; uma completa serve a todos.
    fn deliver(&self, media: &Media, info: Option<&Media>) {
        let key = matches!(media, Media::Video { key: true, .. });
        let delta = matches!(media, Media::Video { key: false, .. });
        for seat in self.seats.lock().unwrap().iter_mut().filter(|seat| !(delta && seat.fresh)) {
            if key
                && std::mem::take(&mut seat.fresh)
                && let Some(info) = info
            {
                let _ = seat.output.send(info.clone());
            }
            if key || delta {
                seat.pace.handed();
            }
            let _ = seat.output.send(media.clone());
        }
    }

    fn someone_waits(&self) -> bool {
        self.seats.lock().unwrap().iter().any(|seat| seat.fresh)
    }
}
