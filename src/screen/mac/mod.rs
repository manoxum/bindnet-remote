//! O ecrã de um Mac: ScreenCaptureKit captura e o VideoToolbox codifica na placa gráfica, sem
//! mais nada para instalar.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod annexb;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod size;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod turn;

#[cfg(target_os = "macos")]
pub mod capture;
#[cfg(target_os = "macos")]
mod encoder;
#[cfg(target_os = "macos")]
mod settings;
#[cfg(target_os = "macos")]
mod share;

#[cfg(target_os = "macos")]
pub use share::share;
