//! Deixar outro computador responder aos UAC e desbloquear com o PIN dentro da projeção. À parte do `enable`: não dá nem retira janelas
//! de administrador ou o ecrã bloqueado.
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

use bindnet_uac::view::{REVEAL_SIZE, Tries};
use bindnet_uac::{Grant, PublicKey, fingerprint};
use windows_sys::Win32::Foundation::HANDLE;

use super::talk::{Vault, talk};
use super::window::{News, Teller, Typed, Window};
use super::{elevated, installed, with_service};
use crate::windows::pipe::enrol_line;
use crate::windows::registry::{grant, unlock, view};
use crate::windows::system::{INFORMATION, QUESTION, YES, event, message};
use crate::windows::{Result, log};

pub fn enable() -> Result {
    if !elevated("enable-view")? {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|problem| problem.to_string())?;
    if !installed(&exe) {
        return Err("corra o bindnet-uac instalado em Program Files".into());
    }
    let stop = event().ok_or("sem recursos")?;
    let (send, typed) = channel();
    let window = Window::new(send);
    let teller = window.teller();
    std::thread::scope(|scope| {
        // Um identificador do sistema serve em qualquer fio, e este acaba antes de ele se fechar.
        let end = stop.0 as usize;
        scope.spawn(move || {
            let done = attempt(&exe, end as HANDLE, &teller, &typed).map(|done| {
                if let Some((key, grant)) = done {
                    log::line(&format!("na projeção: {} para {}", told(grant), fingerprint(&key)));
                    teller.tell(News::Done);
                }
            });
            if let Err(why) = done {
                log::line("ver e responder na projeção: não ficou ligado");
                teller.tell(News::Failed(why));
            }
        });
        let shown = window.run();
        stop.signal();
        shown
    })
}

fn told(grant: Grant) -> &'static str {
    match (grant.view, grant.far, grant.unlock) {
        (true, true, true) => "UAC também pela internet, e PIN",
        (true, true, false) => "UAC também pela internet",
        (true, false, true) => "UAC e PIN, na rede local",
        (true, false, false) => "UAC na rede local",
        _ => "PIN na rede local",
    }
}

/// «Voltar a permitir», à frente do computador: esquece os PIN errados de quem já está autorizado, e não autoriza ninguém.
pub fn revive() -> Result {
    if !elevated("allow-pin")? {
        return Ok(());
    }
    if unlock::unlockers().is_empty() {
        return Err("nenhum computador está autorizado a desbloquear este com o PIN".into());
    }
    let question = "Houve 6 PIN errados escritos noutro computador.\n\nVoltar a permitir que se desbloqueie este com o PIN, a partir dos computadores já autorizados?\n\nSe não foi você nem alguém que conhece, responda «Não» e retire o acesso.";
    if message(question, QUESTION) == YES {
        unlock::change(bindnet_uac::lock::Attempts::reset)?;
        log::line("desbloquear pela projeção: voltou-se a permitir");
        message("O PIN volta a servir.", INFORMATION);
    }
    Ok(())
}

fn attempt(exe: &Path, stop: HANDLE, teller: &Teller, typed: &Receiver<Typed>) -> Result<Option<(PublicKey, Grant)>> {
    // O canal só se cria uma vez: é ele que impede duas janelas de gastarem a mesma conta de tentativas.
    let mut line = enrol_line(REVEAL_SIZE).map_err(|_| "Não se pôde começar. Veja se já há uma janela destas aberta neste computador.")?;
    talk(&mut line, &mut Registry(exe), stop, || teller.tell(News::Code), typed)
}

struct Registry<'a>(&'a Path);

impl Vault for Registry<'_> {
    fn identity(&mut self) -> Result<PublicKey> {
        view::own()
    }

    fn tries(&mut self) -> Result<Tries> {
        Ok(Tries::load(view::tries()?.as_deref(), SystemTime::now()))
    }

    fn keep(&mut self, tries: &Tries) -> Result {
        view::keep_tries(&tries.bytes())
    }

    fn admit(&mut self, key: PublicKey, grant: Grant) -> Result {
        with_service(self.0, || grant::admit(key, grant))
    }
}
