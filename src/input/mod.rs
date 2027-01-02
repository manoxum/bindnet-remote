//! Rato e teclado deste computador: capturar os que saem, injetar os que chegam. As teclas
//! e botões usam sempre os códigos evdev do Linux.
mod acts;
pub mod edge;
pub mod grid;
pub mod held;
pub mod keys;
#[cfg(any(target_os = "macos", test))]
pub mod mac;
#[cfg(any(windows, test))]
mod pointer_art;
mod presence;
#[cfg(any(windows, target_os = "macos", test))]
mod repeat;
#[cfg(any(windows, target_os = "macos"))]
mod single;
pub mod span;
#[cfg(target_os = "linux")]
#[path = "portal/mod.rs"]
mod system;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod system;
#[cfg(target_os = "macos")]
use mac as system;

pub use acts::{inject, next_act};
pub use presence::{Presence, Watching, watch_person};
#[cfg(all(windows, not(test)))]
pub use system::elevation;
#[cfg(windows)]
pub use system::monitor_list;
#[cfg(all(windows, not(test)))]
pub use system::take_system_keys;
pub use system::{Extension, Host, Idle, apply_layout, capture, monitors, screen_size};
#[cfg(target_os = "linux")]
pub use system::{identify, layout_notice, window_capture_allowed, window_cast};
#[cfg(all(windows, not(test)))]
pub use system::{
    uac_allows, uac_enrol_carry, uac_knows, uac_knows_view, uac_listed, uac_retire, uac_unlock_forward, uac_unlocks, uac_view_close, uac_view_forward,
};
#[cfg(windows)]
pub use system::{uac_close, uac_forward};

/// Só o GNOME tem esta proteção.
#[cfg(not(target_os = "linux"))]
pub fn layout_notice() -> &'static str {
    ""
}

use crate::wire::frames::Side;
use edge::Area;

/// O que, neste computador, não aceita os gestos deste programa (só no Windows).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Barrier {
    #[default]
    None,
    /// Uma janela de administrador tem o foco: não recebe teclas nossas, mas as outras janelas recebem
    /// cliques, e é assim que se sai dela.
    Window,
    /// O ecrã seguro (UAC, bloqueio): nada passa até ele sair.
    Secure,
}

/// O que a captura conta.
#[derive(Debug)]
#[cfg_attr(windows, allow(dead_code))]
pub enum Input {
    /// O cursor empurrou uma borda, neste ponto; a partir daqui tudo vem para nós.
    Activated {
        side: Side,
        x: f64,
        y: f64,
    },
    /// O sistema devolveu o rato por sua conta.
    Deactivated,
    /// Está em foco uma janela que não aceita os gestos deste programa (de administrador, no Windows).
    #[cfg_attr(not(windows), allow(dead_code))]
    Blocked(Barrier),
    /// Há um UAC que este computador deixa responder à distância (o desafio do `bindnet-uac`);
    /// vazio: saiu.
    #[cfg_attr(not(windows), allow(dead_code))]
    Uac(Vec<u8>),
    /// Do `bindnet-uac`, para quem vê um UAC na projeção: o desafio, a oferta e depois os pedaços; vazio: o canal fechou.
    #[cfg_attr(not(windows), allow(dead_code))]
    UacView(Vec<u8>),
    /// Do `bindnet-uac`, a resposta a cada mensagem de quem desbloqueia, por ordem (vazia: não aceitou); `None`: o canal fechou.
    #[cfg_attr(not(windows), allow(dead_code))]
    Unlock(Option<Vec<u8>>),
    /// Ecrãs deste computador, no total.
    Screen(Area),
    Motion(f32, f32),
    Button(u16, bool),
    /// 120 por passo; positivo desce ou vai para a direita.
    Scroll(i32, i32),
    Key(u16, bool),
    /// A captura não está disponível; texto para a pessoa. Vazio: voltou a funcionar.
    Problem(String),
    /// Só para o registo: porque é que a captura não levou o rato.
    #[cfg_attr(not(windows), allow(dead_code))]
    Note(&'static str),
}

/// O que se pede à captura.
#[derive(Debug, PartialEq)]
pub enum Grab {
    /// Bordas que levam a algum lado.
    Edges(edge::borders::Borders),
    /// Devolve o rato, com o cursor neste ponto.
    Release(Option<(f64, f64)>),
    /// Enquanto este computador é controlado, as bordas não contam.
    Suspend(bool),
    /// «Retomar»: a captura que o sistema parou ou recusou volta a pedir-se. A correr, nada muda.
    Again,
}

/// O que se faz no ecrã controlado, seja este computador ou um celular por adb.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Põe o cursor junto a uma borda, na posição 0 a 1.
    Enter(Side, f64),
    /// O mesmo, num dos monitores anunciados.
    EnterScreen(u8, Side, f64),
    Motion(f32, f32),
    /// Posição no ecrã visto, de 0 a 1.
    Point(f64, f64),
    Button(u16, bool),
    Scroll(i32, i32),
    Key(u16, bool),
    Text(String),
}

/// Ligação que o processo de captura do ecrã tem de herdar.
#[cfg(target_os = "linux")]
pub type Keep = Option<std::os::fd::OwnedFd>;
#[cfg(windows)]
pub type Keep = Option<()>;

/// De onde se tira a imagem deste computador: no Linux um elemento do GStreamer, no Windows
/// `screen` ou `window:<identificador>`.
#[cfg(not(target_os = "macos"))]
// No Windows o tamanho vem da própria captura.
#[cfg_attr(windows, allow(dead_code))]
pub struct Source {
    pub element: String,
    pub width: f64,
    pub height: f64,
    pub keep: Keep,
}
