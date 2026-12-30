//! Janela solta: com o controle aceite, arrastar uma janela pela borda faz o outro nó mostrar só
//! ela, sem a barra da página, e devolver rato e teclado. A aplicação continua a correr aqui.
//!
//! O percurso reaproveita o que já há: o outro nó abre o visor de sempre, pede a imagem (VIEW),
//! recebe-a (VIDEO) e devolve os gestos de sempre; fechar o visor (VIEW_STOP) termina. A única
//! moldura nova é WINDOW_OPEN. Nada que venha da rede escolhe a janela: quem a escolhe é o
//! arrasto feito aqui, e a rede só conhece «a janela deste nó».
// Onde ainda não há origem, o arrasto e as teclas ficam por usar (ver `system`).
#![cfg_attr(not(windows), allow(dead_code))]

pub mod consent;
pub mod detect;
#[cfg(not(target_os = "macos"))]
pub mod doors;
pub mod drag;
pub mod keys;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod log;
pub mod origin;
pub mod protocol;
#[cfg(not(target_os = "macos"))]
pub mod stream;
pub mod system;
#[cfg(windows)]
pub mod windows;
