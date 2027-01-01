//! Uma atualização não corta o controle: o instalador fecha quem lançou este agente, mas ele fica a
//! correr sozinho, com os últimos acordos, até o agente novo arrancar e lhe pedir o lugar.
use std::fs::OpenOptions;
use std::os::windows::io::IntoRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::time::{Instant, sleep};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, STD_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
use windows_sys::Win32::System::Threading::{CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject};

/// Só existe enquanto um agente espera por quem o renda; vale na sessão do Windows desta pessoa.
const PLACE: &str = "Local\\BindnetRemoteHandover";
/// Sem ninguém que o renda, a atualização correu mal: este agente acaba como sempre.
const LONGEST: Duration = Duration::from_secs(5 * 60);
/// O que se espera que o antigo largue as portas e os ganchos.
const LEAVING: Duration = Duration::from_secs(2);
const LOOK: Duration = Duration::from_millis(20);

static ALONE: AtomicBool = AtomicBool::new(false);

/// O instalador está a trocar os programas: nada se abre da pasta deles.
pub fn alone() -> bool {
    ALONE.load(Ordering::Relaxed)
}

struct Event(HANDLE);

impl Event {
    fn create(name: &str) -> Option<Event> {
        // SAFETY: nome local, terminado em zero, e a pega fecha-se em `drop`.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, wide(name).as_ptr()) };
        (!event.is_null()).then_some(Event(event))
    }

    fn open(name: &str) -> Option<Event> {
        // SAFETY: como acima.
        let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr()) };
        (!event.is_null()).then_some(Event(event))
    }

    fn asked(&self) -> bool {
        // SAFETY: a pega é nossa; sem espera nenhuma.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: a pega é nossa e fecha-se uma vez.
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// O instalador anunciou-se. Escrever para quem já fechou fazia cair este agente: o registo passa a
/// ir direto para o ficheiro, antes de isso acontecer.
#[cfg_attr(test, allow(dead_code))]
pub fn prepare() {
    let own = std::env::current_exe().unwrap_or_default();
    let record = own.ancestors().nth(2).map(|folder| folder.join("agent.log"));
    redirect(STD_ERROR_HANDLE, record.as_deref().unwrap_or("NUL".as_ref()));
}

fn redirect(which: STD_HANDLE, to: &std::path::Path) {
    let Ok(file) = OpenOptions::new().append(true).open(to).or_else(|_| OpenOptions::new().write(true).open("NUL")) else { return };
    // SAFETY: a pega fica aberta até o processo acabar.
    unsafe { SetStdHandle(which, file.into_raw_handle()) };
}

/// Quem lançou este agente fechou. Fora de uma atualização volta logo, e o agente acaba.
pub async fn stay() {
    if !crate::hub::resume::updating() {
        return;
    }
    prepare();
    redirect(STD_OUTPUT_HANDLE, "NUL".as_ref());
    eprintln!("atualização a meio: o controle continua até o agente novo arrancar");
    let relieved = wait(PLACE, LONGEST).await;
    eprintln!("atualização: {}", if relieved { "o agente novo arrancou, este sai" } else { "ninguém rendeu este agente em 5 minutos, sai" });
}

/// `true`: chegou quem o rende.
async fn wait(place: &str, longest: Duration) -> bool {
    let Some(event) = Event::create(place) else { return false };
    ALONE.store(true, Ordering::Relaxed);
    let until = Instant::now() + longest;
    while !event.asked() {
        if Instant::now() > until {
            return false;
        }
        sleep(LOOK).await;
    }
    true
}

/// Rende o agente que tenha ficado de uma atualização, e espera que ele saia.
pub async fn take_over() {
    if relieve(PLACE).await {
        eprintln!("arranque: o agente anterior entregou o lugar");
    }
}

async fn relieve(place: &str) -> bool {
    let Some(event) = Event::open(place) else { return false };
    // SAFETY: a pega é nossa.
    unsafe { SetEvent(event.0) };
    drop(event);
    let until = Instant::now() + LEAVING;
    while Event::open(place).is_some() && Instant::now() < until {
        sleep(LOOK).await;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_old_agent_leaves_when_the_new_one_arrives() {
        let place = format!("Local\\BindnetTest{}", std::process::id());
        assert!(!relieve(&place).await, "sem atualização não há quem render");
        let (left, arrived) = tokio::join!(wait(&place, Duration::from_secs(5)), async {
            sleep(Duration::from_millis(50)).await;
            relieve(&place).await
        });
        assert!(left && arrived);
        assert!(Event::open(&place).is_none(), "o lugar fica livre");
        assert!(!wait(&place, Duration::from_millis(30)).await, "sem ninguém, acaba sozinho");
        ALONE.store(false, Ordering::Relaxed);
    }
}
