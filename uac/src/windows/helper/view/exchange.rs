//! O que passa pelo canal numa conversa: a apresentação, as imagens e as respostas, e o fim.
use std::time::{Duration, Instant};

use bindnet_uac::view::{Channel, Offer, Stage, Talk};
use bindnet_uac::{PublicKey, Refused};
use windows_sys::Win32::Foundation::HANDLE;

use crate::windows::pipe::{Heard, Line};

/// Um agente que não lê durante isto não está a mostrar nada.
const PATIENCE: Duration = Duration::from_secs(1);
/// Quanto pode demorar a resposta à oferta. Sem ela larga-se o agente, para outro poder entrar.
const GREETING: Duration = Duration::from_secs(3);

/// A apresentação: só depois dela se capta alguma coisa.
pub fn greet(line: &mut Line, offer: &mut Offer, challenge: &[u8], stop: HANDLE) -> Option<(PublicKey, Channel)> {
    if !say(line, challenge, PATIENCE) || !say(line, offer.message(), PATIENCE) {
        return None;
    }
    let asked = Instant::now();
    loop {
        let left = GREETING.checked_sub(asked.elapsed())?;
        match line.read(stop, left) {
            Heard::Message(answer) => match offer.accept(&answer, Instant::now()) {
                Ok(joined) => return Some(joined),
                Err(Refused::Closed | Refused::Expired) => return None,
                Err(_) => {}
            },
            Heard::Nothing => {}
            Heard::Stop | Heard::Closed => return None,
        }
    }
}

/// Com o comprimento à frente: o agente lê o canal aos bocados.
fn say(line: &mut Line, message: &[u8], patience: Duration) -> bool {
    line.write(&[&(message.len() as u32).to_be_bytes(), message].concat(), patience)
}

/// Diz-se que o pedido saiu.
pub fn goodbye(line: &mut Line, talk: Talk) {
    if let Some(last) = talk.end(Instant::now()) {
        say(line, &last, Duration::from_millis(150));
    }
}

/// Até o pedido sair, quem vê se ir embora ou alguma coisa não bater certo.
pub fn exchange(line: &mut Line, talk: &mut Talk, screen: &mut impl Stage, stop: HANDLE) {
    loop {
        // Entre dois pedaços ouve-se sempre: a mandar tudo de seguida, os dois ficavam à espera um do outro.
        let patience = match talk.next(Instant::now(), screen) {
            Ok(Some(message)) if say(line, &message, PATIENCE) => Duration::ZERO,
            Ok(None) => talk.idle(Instant::now()),
            _ => return,
        };
        match line.read(stop, patience) {
            Heard::Message(message) => {
                if !talk.hear(&message, Instant::now(), screen).unwrap_or(false) {
                    return;
                }
            }
            Heard::Nothing => {}
            Heard::Stop | Heard::Closed => return,
        }
    }
}
