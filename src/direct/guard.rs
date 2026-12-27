use std::sync::{Arc, Weak};

use bindnet_p2p::home::{self, User};

use crate::link::Link;

/// Fecha o canal quando se larga: a meio, a sessão não pode deixar um que já não leva nada. Também
/// o fecha, e avisa, se o fio da rede direta parar.
pub struct Guard(Arc<Watched>);

struct Watched {
    link: Arc<Link>,
    closed: Box<dyn Fn() + Send + Sync>,
}

impl Guard {
    pub fn new(link: Arc<Link>, closed: impl Fn() + Send + Sync + 'static) -> Guard {
        let elsewhere = link.udp || link.medium.kind == super::MEDIUM;
        let watched = Arc::new(Watched { link, closed: Box::new(closed) });
        if elsewhere {
            let user: Weak<Watched> = Arc::downgrade(&watched);
            home::watch(user);
        }
        Guard(watched)
    }
}

impl User for Watched {
    fn stranded(&self) {
        self.link.close();
        (self.closed)();
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.link.close();
    }
}
