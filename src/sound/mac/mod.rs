//! O som de um Mac, só com o que o sistema traz: ScreenCaptureKit para ouvir o que toca aqui,
//! o Opus do AudioToolbox, e uma fila de som para tocar o que vem de outro nó.
// As contas dos blocos servem também o Windows.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) mod blocks;

#[cfg(target_os = "macos")]
mod converter;
#[cfg(target_os = "macos")]
mod listen;
#[cfg(target_os = "macos")]
mod opus;
#[cfg(target_os = "macos")]
mod speaker;

#[cfg(target_os = "macos")]
pub use {listen::listen, speaker::run};
