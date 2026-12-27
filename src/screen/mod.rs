//! Ver e ouvir o outro nó: quem mostra codifica, quem vê abre uma janela do navegador.
mod browser;
#[cfg(any(not(target_os = "macos"), test))]
pub(crate) mod gdp;
#[cfg(not(target_os = "macos"))]
pub(crate) mod gst;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod mac;
mod nal;
#[cfg(not(target_os = "macos"))]
mod pipeline;
mod quality;
mod recorder;
mod stream;
pub mod viewer;

#[cfg(target_os = "linux")]
pub use pipeline::launch;
pub use stream::{show_phone, stream};

#[cfg(target_os = "macos")]
use mac::share;
#[cfg(not(target_os = "macos"))]
use pipeline::share;
use recorder::record;

use tokio::sync::mpsc::UnboundedSender;

/// O que sai de quem mostra.
pub enum Media {
    Info { width: u32, height: u32 },
    Video { key: bool, micros: u64, data: Vec<u8> },
    Problem(String),
}

pub type Output = UnboundedSender<Media>;
