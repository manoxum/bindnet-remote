//! O que os túneis de todos os nós guardam ao mesmo tempo: o limite é do processo, não de cada nó.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};

use tokio::sync::Notify;

#[derive(Default)]
struct Share {
    held: AtomicU64,
    sending: AtomicU64,
    /// Ligações abertas, e as que agora trazem dados ou os têm por ler.
    open: AtomicU64,
    moving: AtomicU64,
    /// Acorda quem reparte o que este túnel tem para fazer.
    wake: Arc<Notify>,
}

/// O que um túnel recebe agora, ou todos.
#[derive(Clone, Copy, Default)]
pub struct Load {
    pub held: u64,
    pub open: u64,
    pub moving: u64,
}

/// As contas de todos os túneis.
#[derive(Clone, Default)]
pub struct Everyone(Arc<Mutex<Vec<Weak<Share>>>>);

static EVERYONE: LazyLock<Everyone> = LazyLock::new(Everyone::default);

/// A conta de um túnel, dentro da de todos.
pub struct Memory {
    mine: Arc<Share>,
    everyone: Everyone,
}

impl Memory {
    /// Nos ensaios, que correm a par, cada túnel faz a sua conta.
    pub fn new() -> Memory {
        Memory::among(if cfg!(test) { Everyone::default() } else { EVERYONE.clone() })
    }

    pub fn among(everyone: Everyone) -> Memory {
        let mine = Arc::new(Share::default());
        let mut all = everyone.0.lock().unwrap();
        all.retain(|share| share.strong_count() > 0);
        all.push(Arc::downgrade(&mine));
        drop(all);
        Memory { mine, everyone }
    }

    fn all(&self, of: impl Fn(&Share) -> &AtomicU64) -> u64 {
        self.everyone.0.lock().unwrap().iter().filter_map(Weak::upgrade).map(|share| of(&share).load(Ordering::Relaxed)).sum()
    }

    /// Este túnel recebe agora `mine`; devolve o de todos.
    pub fn hold(&self, mine: Load) -> Load {
        self.mine.held.store(mine.held, Ordering::Relaxed);
        self.mine.open.store(mine.open, Ordering::Relaxed);
        self.mine.moving.store(mine.moving, Ordering::Relaxed);
        Load { held: self.all(|share| &share.held), open: self.all(|share| &share.open), moving: self.all(|share| &share.moving) }
    }

    /// É este túnel o que mais guarda? Se não for, acorda o que é, para ser ele a largar.
    pub fn heaviest(&self) -> bool {
        let all = self.everyone.0.lock().unwrap();
        let held = |share: &Arc<Share>| share.held.load(Ordering::Relaxed);
        let Some(most) = all.iter().filter_map(Weak::upgrade).max_by_key(held) else { return true };
        let mine = held(&self.mine) >= held(&most);
        if !mine {
            most.wake.notify_one();
        }
        mine
    }

    pub fn wake(&self) -> Arc<Notify> {
        self.mine.wake.clone()
    }

    /// Este túnel tem agora `sending` por confirmar; devolve o total.
    pub fn send(&self, sending: u64) -> u64 {
        self.mine.sending.store(sending, Ordering::Relaxed);
        self.all(|share| &share.sending)
    }
}
