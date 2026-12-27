//! O fio próprio da rede direta. A biblioteca QUIC lê pacotes de fora: se falhar por dentro, este
//! fio para ali mesmo, avisa quem o usava e o resto do programa continua pelos outros canais.
//!
//! Não se desfaz o que estava a meio: as trancas da biblioteca ficam estragadas e largá-las falhava
//! outra vez, o que terminava o programa. Por isso nada fora deste fio toca nela.
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Weak};

use tokio::runtime::{Builder, Handle};
use tokio::task::AbortHandle;

/// Falhas ao fim das quais não se tenta mais até o programa voltar a abrir.
const ENOUGH: usize = 3;

static STARTED: AtomicBool = AtomicBool::new(false);
static FAILURES: AtomicUsize = AtomicUsize::new(0);
static HOME: Mutex<Option<Handle>> = Mutex::new(None);
static USERS: Mutex<Vec<Weak<dyn User>>> = Mutex::new(vec![]);

thread_local! {
    static HERE: Cell<bool> = const { Cell::new(false) };
}

/// Quem depende deste fio e tem de saber que ele parou.
pub trait User: Send + Sync {
    fn stranded(&self);
}

/// Uma vez, no início do programa. Sem isto tudo corre no fio de quem chama (ensaios).
pub fn start() {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |failure| {
        usual(failure);
        if HERE.get() {
            strand();
        }
    }));
}

/// Corre antes de alguma coisa se desfazer, e não volta: o fio fica parado para sempre.
fn strand() {
    eprintln!("rede direta: falha interna; continua-se pelos outros canais");
    FAILURES.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut home) = HOME.try_lock() {
        *home = None;
    }
    let users = USERS.try_lock().map(|mut users| std::mem::take(&mut *users)).unwrap_or_default();
    users.iter().filter_map(Weak::upgrade).for_each(|user| user.stranded());
    loop {
        std::thread::park();
    }
}

/// Avisa `user` se o fio parar.
pub fn watch(user: Weak<dyn User>) {
    let mut users = USERS.lock().unwrap();
    users.retain(|user| user.strong_count() > 0);
    users.push(user);
}

/// Ainda se confia na biblioteca.
pub fn reliable() -> bool {
    FAILURES.load(Ordering::Relaxed) < ENOUGH
}

/// Corre `work` neste fio; `None` se já falhou vezes a mais.
pub fn spawn(work: impl Future<Output = ()> + Send + 'static) -> Option<AbortHandle> {
    if !STARTED.load(Ordering::Relaxed) {
        return Some(tokio::spawn(work).abort_handle());
    }
    reliable().then(|| handle().map(|home| home.spawn(work).abort_handle())).flatten()
}

fn handle() -> Option<Handle> {
    let mut home = HOME.lock().unwrap();
    if home.is_none() {
        let runtime = Builder::new_current_thread().enable_all().build().ok()?;
        *home = Some(runtime.handle().clone());
        let live = move || {
            HERE.set(true);
            runtime.block_on(std::future::pending::<()>());
        };
        std::thread::Builder::new().name("bindnet-direct".into()).spawn(live).ok()?;
    }
    home.clone()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc::{Sender, channel};
    use std::time::Duration;

    use super::*;

    struct Tell(Mutex<Sender<()>>);

    impl User for Tell {
        fn stranded(&self) {
            self.0.lock().unwrap().send(()).unwrap();
        }
    }

    struct Fragile;

    impl Drop for Fragile {
        fn drop(&mut self) {
            panic!("ao largar");
        }
    }

    /// Num processo à parte: a partir daqui os outros ensaios corriam também neste fio. Sem `--nocapture`
    /// o próprio cargo fica à espera do texto do fio parado.
    #[test]
    #[ignore = "corre sozinho: cargo test -p bindnet-p2p -- --ignored --nocapture a_failure"]
    fn a_failure_inside_leaves_the_program_running() {
        start();
        let (tell, told) = channel();
        let user: Arc<dyn User> = Arc::new(Tell(Mutex::new(tell)));
        for left in (0..ENOUGH).rev() {
            watch(Arc::downgrade(&user));
            spawn(async {
                let _twice = (Fragile, Fragile);
                panic!("falha de ensaio");
            })
            .unwrap();
            told.recv_timeout(Duration::from_secs(2)).expect("ninguém avisou");
            assert_eq!(reliable(), left > 0);
        }
        assert!(spawn(async {}).is_none());
    }
}
