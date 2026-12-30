//! A razão de cada arrasto que não passou, para o registo do agente. Só textos fixos: nunca títulos,
//! nomes nem caminhos. Corre nos acontecimentos de janelas, fora do caminho da imagem e do rato.
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A mesma razão seguida não se repete neste tempo: o outro nó não enche o registo.
const AGAIN: Duration = Duration::from_secs(5);

static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub fn note(message: &str) {
    note_as("janela", message);
}

/// O mesmo para outro assunto, com a sua palavra à frente.
pub fn note_as(area: &str, message: &str) {
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let now = Instant::now();
    if last.as_ref().is_some_and(|(said, at)| said == message && now.duration_since(*at) < AGAIN) {
        return;
    }
    *last = Some((message.into(), now));
    eprintln!("{area}: {message}");
}
