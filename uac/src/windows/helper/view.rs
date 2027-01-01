//! Mostrar um UAC a quem projeta e carregar por ele. Corre à parte dos gestos da borda, no mesmo processo; quem
//! decide o que conta é `bindnet_uac::view`. Nunca se regista o que se viu nem onde se carregou.
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bindnet_uac::view::{Channel, HELLO_SIZE, Offer, Stage, Talk, challenge};
use bindnet_uac::{Mode, PublicKey, Refused, fingerprint};
use windows_sys::Win32::Foundation::HANDLE;

mod stage;
#[cfg(test)]
mod tests;

use crate::windows::observe::{Target, asks};
use crate::windows::pipe::{Heard, Line, view_line};
use crate::windows::{Result, inject, log, registry};
use stage::Screen;

/// Um agente que não lê durante isto não está a mostrar nada.
const PATIENCE: Duration = Duration::from_secs(1);
/// Depois de uma conversa falhada, para não se recomeçar sem parar.
const PAUSE: Duration = Duration::from_millis(300);

/// Alguém responde pela projeção: os gestos da borda esperam, porque não dizem que imagem foi vista.
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

/// O pedido saiu: dá tempo a que se diga isso a quem o via, antes de o processo acabar.
pub fn farewell() {
    let started = Instant::now();
    while busy() && started.elapsed() < Duration::from_millis(250) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// À parte, para não atrasar quem entra pela borda. Sem ninguém autorizado, nem começa.
pub fn start(session: u32, consent: u32, started: Instant) {
    if registry::viewers().is_empty() {
        return;
    }
    std::thread::spawn(move || {
        if let Err(problem) = run(session, consent, started) {
            log::once(&format!("ver na projeção: {problem}"));
        }
    });
}

fn run(session: u32, consent: u32, started: Instant) -> Result {
    let identity = registry::identity().ok_or("falta a identidade deste computador; volte a ligar")?;
    let target = Target::open(session, consent).ok_or("não se confirmou o pedido")?;
    // Se pode pedir senha, não se oferece nada: fica o aviso.
    if !asks(session).only_confirms() {
        log::once("ver na projeção: este pedido pode levar senha, ou não se sabe; não se mostra");
        return Ok(());
    }
    let challenge = challenge().ok_or("sem números ao acaso")?;
    let mut offer = Offer::new(&identity, &challenge, registry::viewers(), started).map_err(|why| format!("oferta: {why:?}"))?;
    let mut line = view_line(session)?;
    while started.elapsed() < Mode::Prompt.life() && line.connect(target.process())? {
        let over = converse(&mut line, &mut offer, &challenge, &target, session);
        BUSY.store(false, Ordering::SeqCst);
        if over {
            break;
        }
        line.leave();
        std::thread::sleep(PAUSE);
        offer.again(&identity).map_err(|why| format!("oferta: {why:?}"))?;
    }
    Ok(())
}

/// Uma conversa com um agente. `true`: o pedido saiu.
fn converse(line: &mut Line, offer: &mut Offer, challenge: &[u8], target: &Target, session: u32) -> bool {
    let stop = target.process();
    let Some((who, channel)) = greet(line, offer, challenge, stop) else {
        return !target.alive();
    };
    BUSY.store(true, Ordering::SeqCst);
    inject::release(false);
    log::line(&format!("a ver um UAC na projeção: {}", fingerprint(&who)));
    let (mut talk, mut screen) = (Talk::new(channel), Screen::new(target, session));
    exchange(line, &mut talk, &mut screen, stop);
    // Pergunta-se ao processo: a conversa pode ter acabado por ele sair, e não o contrário.
    let over = !target.alive();
    let count = talk.count();
    log::line(&format!("fechado na projeção: {} respostas aceites, {} recusadas ({} seguidas)", count.done, count.refused, count.streak));
    if over {
        goodbye(line, talk);
    }
    over
}

/// A apresentação: só depois dela se capta alguma coisa.
fn greet(line: &mut Line, offer: &mut Offer, challenge: &[u8], stop: HANDLE) -> Option<(PublicKey, Channel)> {
    if !line.write(challenge, PATIENCE) || !line.write(offer.message(), PATIENCE) {
        return None;
    }
    loop {
        match line.read(stop, PATIENCE) {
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

/// Diz-se que o pedido saiu.
fn goodbye(line: &mut Line, talk: Talk) {
    if let Some(last) = talk.end(Instant::now()) {
        line.write(&last, Duration::from_millis(150));
    }
}

/// Até o pedido sair, quem vê se ir embora ou alguma coisa não bater certo.
fn exchange(line: &mut Line, talk: &mut Talk, screen: &mut impl Stage, stop: HANDLE) {
    loop {
        // Entre dois pedaços ouve-se sempre: a mandar tudo de seguida, os dois ficavam à espera um do outro.
        let patience = match talk.next(Instant::now(), screen) {
            Ok(Some(message)) if line.write(&message, PATIENCE) => Duration::ZERO,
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

/// O maior que quem vê manda: a resposta à oferta.
pub const LARGEST: usize = HELLO_SIZE;
