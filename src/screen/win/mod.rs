//! O ecrã do Windows sem nada para instalar: o sistema capta (Windows.Graphics.Capture) e o
//! Media Foundation codifica em H.264, na placa gráfica quando ela o souber fazer.
mod capture;
mod convert;
mod device;
mod encoder;
mod meter;
mod mft;
mod pointer;
mod run;
mod sample;
pub mod veil;

pub use run::{share, share_source};
