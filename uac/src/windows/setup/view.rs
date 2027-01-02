//! Deixar outro computador ver e responder aos UAC dentro da projeção. À parte do `enable`: não dá nem retira janelas
//! de administrador ou o ecrã bloqueado.
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

use bindnet_uac::view::{REVEAL_SIZE, Tries};
use bindnet_uac::{MAX_CONTROLLERS, PublicKey, fingerprint};
use windows_sys::Win32::Foundation::HANDLE;

use super::talk::{Vault, talk};
use super::window::{News, Teller, Window};
use super::{elevated, installed, with_service};
use crate::windows::pipe::enrol_line;
use crate::windows::registry::{self, view};
use crate::windows::system::event;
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
            let done = attempt(&exe, end as HANDLE, &teller, &typed).map(|key| {
                if let Some(key) = key {
                    log::line(&format!("ver e responder na projeção: ligado para {}", fingerprint(&key)));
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

fn attempt(exe: &Path, stop: HANDLE, teller: &Teller, typed: &Receiver<String>) -> Result<Option<PublicKey>> {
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

    fn admit(&mut self, key: PublicKey) -> Result {
        let mut viewers = registry::viewers();
        if !viewers.contains(&key) {
            if viewers.len() >= MAX_CONTROLLERS {
                return Err("já há o máximo de computadores autorizados; retire o acesso e volte a ligar os que usa".into());
            }
            viewers.push(key);
        }
        with_service(self.0, || view::keep(&viewers))
    }
}
