//! A faixa de largar ficheiros vista pela extensão: perguntar pelo botão, pô-la no lugar e, enquanto
//! existe, tirar a barreira desse lado (senão o rato saía por cima dela).
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

use tokio::sync::oneshot;

use super::{state, tell_shell};
use crate::wire::frames::Side;

/// O lado da faixa aberta, um bit por lado.
static OPEN: AtomicU8 = AtomicU8::new(0);

pub fn ask(side: Side) {
    tell_shell(&format!(r#"{{"c":"held","side":"{}"}}"#, side.name()));
}

pub fn open(side: Side, pid: u32) {
    tell_shell(&format!(r#"{{"c":"strip","side":"{}","pid":{pid}}}"#, side.name()));
    set(1 << side as u8);
}

/// Põe a origem do arrasto (fase 2) debaixo do ponteiro.
pub fn under_pointer(pid: u32) {
    tell_shell(&format!(r#"{{"c":"source","pid":{pid}}}"#));
}

/// A extensão que respondeu sabe fazer `source`, `over` e `escape`: uma antiga não o diz.
static CARRIES: AtomicBool = AtomicBool::new(false);
static OVER: Mutex<Option<(u32, oneshot::Sender<bool>)>> = Mutex::new(None);

pub fn learnt(carries: bool) {
    CARRIES.store(carries, Ordering::Relaxed);
}

pub fn can_carry() -> bool {
    CARRIES.load(Ordering::Relaxed)
}

/// O ponteiro está agora sobre a janela deste processo? Sem resposta, não.
pub async fn over(pid: u32) -> bool {
    let (answer, told) = oneshot::channel();
    *OVER.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((pid, answer));
    tell_shell(&format!(r#"{{"c":"over","pid":{pid}}}"#));
    tokio::time::timeout(Duration::from_millis(500), told).await.is_ok_and(|told| told == Ok(true))
}

pub fn answered(pid: u32, over: bool) {
    if let Some((_, answer)) = OVER.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take_if(|asked| asked.0 == pid) {
        let _ = answer.send(over);
    }
}

pub fn escape() {
    tell_shell(r#"{"c":"escape"}"#);
}

pub fn close() {
    set(0);
}

pub(super) fn holds(side: Side) -> bool {
    OPEN.load(Ordering::Relaxed) & (1 << side as u8) != 0
}

fn set(sides: u8) {
    OPEN.store(sides, Ordering::Relaxed);
    // A captura volta a pôr as barreiras, com a regra nova.
    state().dragging.send_modify(|_| {});
}
