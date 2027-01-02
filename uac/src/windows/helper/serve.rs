//! Uma sessão de uma ponta à outra: o canal, o desafio, os gestos e o fim. Nunca se regista o que
//! se escreveu (no bloqueio passa aqui o PIN ou a senha): só quem controlou e quantos gestos.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use bindnet_uac::{GESTURE_SIZE, Gesture, Helper, Mode, PublicKey, Refused, fingerprint};

use super::view;
use crate::windows::pipe::Pipe;
use crate::windows::{Result, inject, log};

#[derive(Default)]
struct Count {
    accepted: AtomicU32,
    refused: AtomicU32,
    closed: AtomicBool,
}

impl Count {
    /// Com um UAC ou o bloqueio à frente, o que estava premido na secretária da pessoa só se larga
    /// quando ela voltar: espera-se por isso. No bloqueio é ao contrário: desbloqueada, o que ficou
    /// premido larga-se na secretária que agora recebe.
    fn close(&self, mode: Mode) {
        let patience = Duration::from_secs(match mode {
            Mode::Prompt => 0,
            Mode::Window => 600,
            Mode::Lock => 3,
        });
        let started = Instant::now();
        // Com alguém a ver o pedido na projeção, larga-se o que a borda tinha premido, mas a injeção fica aberta.
        while !inject::release(!view::wanted()) && started.elapsed() < patience {
            if mode == Mode::Lock {
                inject::follow_input();
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let (accepted, refused) = (self.accepted.load(Ordering::SeqCst), self.refused.load(Ordering::SeqCst));
        if !self.closed.swap(true, Ordering::SeqCst) && accepted + refused > 0 {
            log::line(&format!("fechado: {accepted} gestos aceites, {refused} recusados"));
        }
    }
}

pub(super) fn serve(
    session: u32,
    mode: Mode,
    authorized: Vec<PublicKey>,
    allowed: impl Fn(&Gesture) -> bool,
    wanted: impl FnMut() -> bool + Send + 'static,
) -> Result {
    let pipe = Pipe::create(session, mode)?;
    let count = Arc::new(Count::default());
    watch(mode, wanted, count.clone());
    pipe.wait()?;
    let (mut helper, challenge) = Helper::start(mode, authorized.clone(), Instant::now()).ok_or("sem números ao acaso")?;
    pipe.write(&challenge)?;
    // Um byte a mais, para uma mensagem maior não passar por uma certa.
    let mut buffer = [0; GESTURE_SIZE + 1];
    let mut known = false;
    while let Some(message) = pipe.read(&mut buffer) {
        match helper.gesture(message, Instant::now()) {
            Ok(gesture) if allowed(&gesture) && inject::act(gesture) => _ = count.accepted.fetch_add(1, Ordering::SeqCst),
            Ok(_) => _ = count.refused.fetch_add(1, Ordering::SeqCst),
            // Perdeu-se um gesto (troca de canal) ou alguém o reteve: nova sessão, no mesmo canal.
            Err(Refused::Gap) => {
                inject::release(false);
                let (next, challenge) = Helper::start(mode, authorized.clone(), Instant::now()).ok_or("sem números ao acaso")?;
                helper = next;
                pipe.write(&challenge)?;
            }
            Err(why) => {
                if count.refused.fetch_add(1, Ordering::SeqCst) < 4 {
                    log::line(&format!("gesto recusado: {why:?}"));
                }
            }
        }
        if let (false, Some(key)) = (known, helper.controller()) {
            known = true;
            let what = match mode {
                Mode::Prompt => "um UAC",
                Mode::Window => "janelas de administrador",
                Mode::Lock => "o ecrã bloqueado",
            };
            log::line(&format!("a controlar {what}: {}", fingerprint(&key)));
        }
        match helper.alive(Instant::now()) {
            Ok(()) => {}
            // Sair com erro faz o serviço esperar antes de lançar outro.
            Err(Refused::Closed) => {
                count.close(mode);
                return Err("demasiadas mensagens erradas no canal".into());
            }
            Err(_) => break,
        }
    }
    count.close(mode);
    Ok(())
}

/// Sai quando deixa de ser preciso, mesmo parado à espera de uma mensagem. `wanted` marca o ritmo.
fn watch(mode: Mode, mut wanted: impl FnMut() -> bool + Send + 'static, count: Arc<Count>) {
    std::thread::spawn(move || {
        let started = Instant::now();
        while wanted() && started.elapsed() < mode.life() {}
        count.close(mode);
        std::process::exit(0);
    });
}
