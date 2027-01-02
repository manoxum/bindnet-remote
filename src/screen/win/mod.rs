//! O ecrã do Windows sem nada para instalar: o sistema capta (Windows.Graphics.Capture) e o
//! Media Foundation codifica em H.264, na placa gráfica quando ela o souber fazer.
mod capture;
mod convert;
mod device;
mod encoder;
mod meter;
mod pointer;
mod run;
pub(super) mod show;
pub mod veil;
mod whose;

pub use run::{share, share_source};
pub use whose::steered_by_viewer;
