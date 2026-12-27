//! A lista de placas, lida fora do fio do controle. Com muitos contentores o sistema demora mais de
//! um milissegundo a dá-la, e isso parava o rato e o teclado a cada volta do estado.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use if_addrs::{Interface, get_if_addrs};
use tokio::time::{Instant, sleep};

const EVERY: Duration = Duration::from_secs(3);
/// Mais velha do que isto, ninguém a está a renovar: lê-se na hora.
const OLD: Duration = Duration::from_secs(10);

pub type List = Arc<Vec<Interface>>;

static KNOWN: Mutex<Option<(Instant, List)>> = Mutex::new(None);

fn keep(list: Vec<Interface>) -> List {
    let list = Arc::new(list);
    *KNOWN.lock().unwrap() = Some((Instant::now(), list.clone()));
    list
}

/// Como estavam há instantes.
pub fn known() -> List {
    let recent = KNOWN.lock().unwrap().as_ref().filter(|(at, _)| at.elapsed() < OLD).map(|(_, list)| list.clone());
    recent.unwrap_or_else(|| keep(get_if_addrs().unwrap_or_default()))
}

/// Como estão agora: para decidir por que meio alguém está ligado.
pub async fn read() -> List {
    let list = tokio::task::spawn_blocking(|| get_if_addrs().unwrap_or_default()).await;
    keep(list.unwrap_or_default())
}

pub async fn watch() {
    loop {
        read().await;
        sleep(EVERY).await;
    }
}
