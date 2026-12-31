//! No Windows o sistema numera cada mudança da área de transferência: ler o número não abre
//! processos nem a tranca.
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;

pub(super) async fn run(changed: UnboundedSender<()>) {
    let mut last = unsafe { GetClipboardSequenceNumber() };
    let mut ticks = tokio::time::interval(Duration::from_millis(500));
    loop {
        ticks.tick().await;
        let now = unsafe { GetClipboardSequenceNumber() };
        if now != std::mem::replace(&mut last, now) && changed.send(()).is_err() {
            return;
        }
    }
}
