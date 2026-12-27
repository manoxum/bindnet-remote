//! Ver e ouvir o outro nó: quem mostra codifica, quem vê abre uma janela do navegador.
pub(crate) mod gdp;
mod nal;
mod pace;
mod pipeline;
mod quality;
mod recorder;
mod stream;
pub mod viewer;

#[cfg(target_os = "linux")]
pub use pipeline::launch;
pub use stream::{show_phone, stream};
#[cfg(test)]
pub(crate) use {pace::Pace, quality::Quality, stream::show};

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
