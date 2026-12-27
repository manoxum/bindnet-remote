//! O que os túneis de todos os nós guardam ao mesmo tempo: o limite é do processo, não de cada nó.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};

#[derive(Default)]
struct Share {
    held: AtomicU64,
    sending: AtomicU64,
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

    /// Este túnel guarda agora `held` à espera de quem lê; devolve o total.
    pub fn hold(&self, held: u64) -> u64 {
        self.mine.held.store(held, Ordering::Relaxed);
        self.all(|share| &share.held)
    }

    /// Este túnel tem agora `sending` por confirmar; devolve o total.
    pub fn send(&self, sending: u64) -> u64 {
        self.mine.sending.store(sending, Ordering::Relaxed);
        self.all(|share| &share.sending)
    }
}
