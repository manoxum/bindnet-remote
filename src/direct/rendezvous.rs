//! Quando se tenta: quem emitiu o emparelhamento começa cada volta e o outro responde-lhe.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bindnet_p2p::home;
use bindnet_p2p::path::routes::Routes;
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep, sleep_until, timeout};

use super::attempt::{MEDIUM, Offers, attempt};
use crate::hub::Task;
use crate::link::{Link, Progress, Set};
use crate::net::rest::rest;
use crate::net::{Connected, interfaces};
use crate::wire::conn::Secret;

const FIRST_PAUSE: Duration = Duration::from_secs(5);
/// Uma rede que não deixa passar raramente muda de ideias.
const MAX_PAUSE: Duration = Duration::from_secs(600);
/// Quem responde não aceita voltas mais seguidas do que isto.
const APART: Duration = Duration::from_secs(3);
/// Mais do que a tentativa mais demorada: só se passa se o fio da rede direta parou.
const LOST: Duration = Duration::from_secs(40);
const LOOK: Duration = Duration::from_secs(1);

/// Um nó, visto do gateway que o apresenta.
pub struct Site {
    pub gateway: Arc<Link>,
    pub links: Arc<Set>,
    pub secret: Secret,
    /// Servidor STUN; vazio = desligado.
    pub stun: Arc<Mutex<String>>,
    /// Este lado sabe separar gestos, som e imagem nesta sessão.
    pub flows: bool,
    pub connected: Box<dyn Fn(Connected) + Send + Sync>,
}

pub struct Rendezvous {
    offers: watch::Sender<Option<Arc<Routes>>>,
    _work: Task,
}

impl Rendezvous {
    /// Vale enquanto existir: fechado o gateway, larga-se. O que já abriu continua.
    pub fn start(site: Site) -> Rendezvous {
        let (offers, waiting) = watch::channel(None);
        let site = Arc::new(site);
        let work = async move {
            match site.secret.issuer {
                true => call(site, waiting).await,
                false => answer(site, waiting).await,
            }
        };
        Rendezvous { offers, _work: Task::spawn(work) }
    }

    /// Chegou um ROUTES; um inválido não vale nada, e só interessa o último.
    pub fn receive(&self, data: &[u8]) {
        if let Ok(routes) = Routes::read(data) {
            self.offers.send_replace(Some(Arc::new(routes)));
        }
    }
}

impl Site {
    fn agreed(&self) -> bool {
        self.links.agreed().either().has(MEDIUM) && home::reliable()
    }

    /// Conta ao painel porque não se tenta.
    fn decline(&self) {
        match self.links.declined(MEDIUM) {
            true => self.links.tell_direct(Some(Progress::Failed("old_peer"))),
            false if self.links.direct() == Some(Progress::Failed("old_peer")) => self.links.tell_direct(None),
            false => {}
        }
    }

    /// Com um canal por perto, ou já com o direto, não há o que ganhar.
    fn served(&self) -> bool {
        self.links.links().iter().any(|link| !link.stale() && ["network", "usb", MEDIUM].contains(&link.medium.kind))
    }

    /// Faz a tentativa no fio da rede direta e junta o canal aos outros.
    async fn run(self: &Arc<Self>, round: u32, offer: Option<Arc<Routes>>, offers: Offers) -> bool {
        self.links.tell_direct(Some(Progress::Connecting));
        let (done, result) = oneshot::channel();
        let site = self.clone();
        let work = home::spawn(async move {
            let found = attempt(&site, round, offer, offers).await;
            // Se o acordo acabou entretanto, o centro já não o reconhece e larga-o.
            let _ = done.send(found.map(|link| (site.connected)(link)));
        });
        let _guard = work.map(Task::from);
        let found = timeout(LOST, result).await.ok().and_then(Result::ok).unwrap_or(Err("timeout"));
        self.links.tell_direct(Some(found.map_or_else(Progress::Failed, |()| Progress::Connected)));
        if let Err(reason) = found {
            eprintln!("internet direta: não abriu ({reason})");
        }
        found.is_ok()
    }
}

async fn call(site: Arc<Site>, offers: Offers) {
    let (mut round, mut pause) = (0, FIRST_PAUSE);
    loop {
        if !site.agreed() || site.served() {
            pause = FIRST_PAUSE;
            site.decline();
            sleep(LOOK).await;
            continue;
        }
        round += 1;
        pause = if site.run(round, None, offers.clone()).await { FIRST_PAUSE } else { (pause * 2).min(MAX_PAUSE) };
        // Mudar de rede ou perder um canal é razão para tentar já, sem o recuo que se acumulou.
        if rest(pause, &site.links, interfaces::addresses).await {
            pause = FIRST_PAUSE;
        }
    }
}

async fn answer(site: Arc<Site>, mut offers: Offers) {
    let mut next = Instant::now();
    while offers.changed().await.is_ok() {
        sleep_until(next).await;
        let offer = offers.borrow_and_update().clone();
        let Some(offer) = offer.filter(|_| site.agreed()) else { continue };
        next = Instant::now() + APART;
        let mut newer = offers.clone();
        tokio::select! {
            _ = site.run(offer.round, Some(offer), offers.clone()) => {}
            // Uma volta nova quer dizer que o outro lado já largou esta.
            _ = newer.changed() => {}
        }
    }
}
