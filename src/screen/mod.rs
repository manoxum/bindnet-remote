//! Ver e ouvir o outro nó: quem mostra codifica, quem vê abre uma janela do navegador.
mod browser;
mod cable;
mod cast;
#[cfg(any(not(target_os = "macos"), test))]
pub(crate) mod gdp;
#[cfg(not(target_os = "macos"))]
pub(crate) mod gst;
#[cfg(any(target_os = "macos", test))]
pub(crate) mod mac;
mod nal;
#[cfg(target_os = "linux")]
mod native;
mod pace;
#[cfg(not(any(target_os = "macos", windows)))]
mod pipeline;
mod quality;
mod recorder;
#[cfg(any(target_os = "macos", windows, test))]
mod size;
mod stream;
pub mod viewer;
#[cfg(windows)]
pub(crate) mod win;

pub use cast::Casts;
#[cfg(target_os = "linux")]
pub use pipeline::launch;
#[cfg(target_os = "linux")]
#[allow(unused_imports)]
pub(crate) use pipeline::share_source;
#[cfg(all(test, target_os = "macos"))]
pub(crate) use stream::show;
#[cfg(not(target_os = "macos"))]
// Até o centro ligar a janela solta, só a usa quem está em `appwindow`.
#[allow(unused_imports)]
pub(crate) use stream::show;
pub use stream::{show_phone, stream};
#[cfg(windows)]
#[allow(unused_imports)]
pub(crate) use win::share_source;
#[cfg(windows)]
pub use win::show::run_if_asked as projection_window;
#[cfg(test)]
pub(crate) use {pace::Pace, quality::Quality};

#[cfg(target_os = "macos")]
use mac::share;
#[cfg(not(any(target_os = "macos", windows)))]
use pipeline::share;
use recorder::record;
#[cfg(windows)]
use win::share;

/// Segundos entre imagens completas: a rede não perde nenhuma e, quando é preciso, recomeça-se
/// por uma. Periódicas, cada uma é um soluço.
const KEY_SECONDS: u32 = 120;

use std::sync::Arc;

use tokio::sync::mpsc::UnboundedSender;

/// O que sai de quem mostra.
#[derive(Clone, Debug, PartialEq)]
pub enum Media {
    Info {
        width: u32,
        height: u32,
    },
    Video {
        key: bool,
        micros: u64,
        data: Arc<Vec<u8>>,
    },
    Problem(String),
    /// A forma da seta, quando é quem vê que a desenha.
    #[cfg_attr(not(windows), allow(dead_code))]
    Cursor(&'static str),
}

pub type Output = UnboundedSender<Media>;
