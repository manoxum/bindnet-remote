//! Escrever pela área de transferência o que o teclado não tem, e repor o que lá estava.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{TEXT, get, put};

/// O que se guarda para repor, do mais específico para o mais simples.
const KINDS: [&str; 4] = ["x-special/gnome-copied-files", "text/uri-list", "image/png", TEXT];

/// O que a pessoa tinha copiado, enquanto se usa a área de transferência para escrever.
pub struct Loan(Option<(&'static str, Vec<u8>)>);

/// Até quando o que lá aparece é do próprio agente, a escrever por um celular ou por quem controla.
static LENT: Mutex<Option<Instant>> = Mutex::new(None);
/// O aviso de o ter reposto ainda vem aí.
const SETTLES: Duration = Duration::from_millis(700);

pub fn lent() -> bool {
    LENT.lock().unwrap().is_some_and(|until| Instant::now() < until)
}

fn lent_for(time: Duration) {
    *LENT.lock().unwrap() = Some(Instant::now() + time);
}

pub async fn lend(text: &str) -> Loan {
    lent_for(Duration::from_secs(10));
    let offered = get("TARGETS").await.map(|list| String::from_utf8_lossy(&list).into_owned()).unwrap_or_default();
    let mut before = None;
    if let Some(kind) = KINDS.into_iter().find(|kind| offered.lines().any(|line| line == *kind)) {
        before = get(kind).await.map(|data| (kind, data));
    }
    tokio::join!(put("primary", TEXT, text.as_bytes()), put("clipboard", TEXT, text.as_bytes()));
    Loan(before)
}

impl Loan {
    pub async fn give_back(self) {
        if let Some((kind, data)) = self.0 {
            put("clipboard", kind, &data).await;
        }
        lent_for(SETTLES);
    }
}
