//! A última vez que alguém mexeu no rato ou no teclado daqui. O relógio do Windows conta também o
//! que os programas injetam (AnyDesk, por exemplo), e isso mandava para casa o ponteiro de outro nó.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use windows_sys::Win32::System::SystemInformation::GetTickCount;

static WATCHING: AtomicBool = AtomicBool::new(false);
static LAST: AtomicU32 = AtomicU32::new(0);

/// Os ganchos estão postos: daqui em diante sabe-se o que é da pessoa.
pub(super) fn watching() {
    LAST.store(unsafe { GetTickCount() }.wrapping_sub(u32::MAX / 2), Ordering::Relaxed);
    WATCHING.store(true, Ordering::Relaxed);
}

/// Um gesto que não foi injetado.
pub(super) fn touched() {
    LAST.store(unsafe { GetTickCount() }, Ordering::Relaxed);
}

/// Há quanto tempo a pessoa não mexe; `None` sem ganchos, quando não se sabe.
pub(crate) fn quiet() -> Option<Duration> {
    WATCHING.load(Ordering::Relaxed).then(|| Duration::from_millis(unsafe { GetTickCount() }.wrapping_sub(LAST.load(Ordering::Relaxed)).into()))
}
