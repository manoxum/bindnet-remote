//! A conversa de ligar quem vê, no processo elevado: o agente só transporta, e pode mentir em tudo. Quem decide é o
//! código que a pessoa lê no outro computador e escreve aqui.
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, SystemTime};

use bindnet_uac::view::{Asked, Tries};
use bindnet_uac::{Grant, PublicKey, Refused};
use windows_sys::Win32::Foundation::HANDLE;

use crate::windows::Result;
use crate::windows::pipe::{Heard, Line};
use crate::windows::system::own_session;

use super::window::Typed;

/// O outro computador responde logo; quem demora é a pessoa.
const PATIENCE: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(20);
const LOOK: Duration = Duration::from_millis(200);
/// Dito ao agente, só para o outro computador o mostrar: não prova nada. Com o código certo diz-se o que ficou (`Grant`).
pub const WRONG: u8 = 0;

/// O que fica guardado neste computador; nos testes, só em memória.
pub trait Vault {
    fn identity(&mut self) -> Result<PublicKey>;
    fn tries(&mut self) -> Result<Tries>;
    fn keep(&mut self, tries: &Tries) -> Result;
    /// Essa chave fica com isto, e só com isto.
    fn admit(&mut self, key: PublicKey, grant: Grant) -> Result;
    /// Quem entrou no canal é da sessão desta janela, e não de outra pessoa com a sua aberta.
    fn ours(&mut self, session: Option<u32>) -> bool {
        session.is_some() && session == own_session()
    }
}

const LEFT: &str = "O outro computador saiu a meio. Recomece nos dois.";

/// Uma só tentativa. `asks`: já se pode escrever o código. `Ok(None)`: a pessoa fechou a janela.
pub fn talk(line: &mut Line, vault: &mut impl Vault, stop: HANDLE, asks: impl FnOnce(), typed: &Receiver<Typed>) -> Result<Option<(PublicKey, Grant)>> {
    loop {
        if !line.connect(stop)? {
            return Ok(None);
        }
        if vault.ours(line.session()) {
            break;
        }
        line.leave();
    }
    let Some(commitment) = hear(line, stop)? else { return Ok(None) };
    let own = vault.identity()?;
    let mut tries = vault.tries()?;
    let answer = Asked::answer(&own, &commitment, &mut tries, SystemTime::now());
    // Antes da resposta, e também recusada: fechar a meio não devolve a tentativa.
    vault.keep(&tries)?;
    let (asked, reply) = answer.map_err(|why| match why {
        Refused::TooSoon => "Já se tentou três vezes. Espere um minuto e recomece nos dois computadores.".into(),
        _ => LEFT.to_string(),
    })?;
    if !line.write(&reply, PATIENCE) {
        return Err(LEFT.into());
    }
    let Some(revealed) = hear(line, stop)? else { return Ok(None) };
    let opened = asked.open(&revealed).map_err(|_| "O outro computador não disse o que tinha prometido. Recomece nos dois.")?;
    asks();
    let (code, grant) = loop {
        match typed.recv_timeout(LOOK) {
            Ok(typed) => break typed,
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
            Err(RecvTimeoutError::Timeout) => {}
        }
        match line.read(stop, SHORT) {
            Heard::Nothing => {}
            Heard::Stop => return Ok(None),
            Heard::Message(_) | Heard::Closed => return Err(LEFT.into()),
        }
    };
    let Some(key) = opened.confirm(&code) else {
        line.write(&[WRONG], PATIENCE);
        return Err("O código não é o que está no outro computador. Nada ficou ligado: recomece nos dois.".into());
    };
    vault.admit(key, grant)?;
    line.write(&[grant.byte()], PATIENCE);
    Ok(Some((key, grant)))
}

fn hear(line: &mut Line, stop: HANDLE) -> Result<Option<Vec<u8>>> {
    match line.read(stop, PATIENCE) {
        Heard::Message(message) => Ok(Some(message)),
        Heard::Stop => Ok(None),
        Heard::Nothing | Heard::Closed => Err(LEFT.into()),
    }
}

#[cfg(test)]
mod tests;
