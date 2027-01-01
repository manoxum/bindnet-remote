//! A interface comum do que depende do sistema de origem. O centro só conhece isto: um sistema
//! novo (GNOME) entra aqui, com as mesmas funções, e anuncia-se com `SOURCE`.
//!
//! Do sistema pede-se: `start` (os acontecimentos), `targets` e `lifts` (bordas), `picture`
//! (como apanhar a janela), `Target` (os gestos presos a ela) e `Mark` (o sinal visível). Um
//! `Target::take` que devolva um `Act` para um apontar é feito tal e qual pelo centro; para
//! botões, rodas e teclas só diz se o gesto se pode fazer. Destino pode ser qualquer sistema.
#[cfg(all(target_os = "linux", not(test)))]
pub use super::linux::{Mark, Target, lift::fetch, lift::lift_cancel, lift::lifts, lift::put, lift::skeleton, picture, targets};
#[cfg(all(windows, not(test)))]
pub use super::windows::{Mark, Target, fetch, lift_cancel, lifts, picture, put, skeleton, targets};
use crate::wire::frames::Side;

/// Este computador sabe ser a origem de uma janela solta.
pub const SOURCE: bool = cfg!(any(windows, target_os = "linux", test));

/// E consegue sê-lo agora.
pub fn available() -> bool {
    #[cfg(all(target_os = "linux", not(test)))]
    return super::linux::available();
    #[cfg(not(all(target_os = "linux", not(test))))]
    SOURCE
}

/// O que o sistema conta sobre janelas, para o centro decidir.
#[derive(Debug)]
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub enum Moved {
    /// Começou um arrasto; `injected`: com um botão posto a pedido de outro nó.
    Started { injected: bool },
    /// Uma janela foi largada com o cursor nestas bordas do ecrã.
    Dropped { window: isize, sides: Vec<Side>, injected: bool },
    /// Uma janela largada fora de qualquer porta: só interessa se aí se vê o ecrã de um nó.
    Landed { window: isize, at: (f64, f64), injected: bool },
    /// Um visor do Bindnet largado numa borda: não se apanha, muda-se o espelho.
    Mirror { title: String, sides: Vec<Side>, injected: bool },
    /// A janela solta fechou, foi minimizada ou a pessoa puxou-a de volta.
    Lost(isize),
    /// O rato empurra uma borda com um botão premido: pode ser um arrasto de ficheiros.
    Held(Side),
    /// Ficheiros largados no círculo «Enviar para» desse lado.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    Files { side: Side, paths: Vec<std::path::PathBuf> },
    /// Mudou de tamanho: a imagem tem de recomeçar.
    Resized(isize),
    /// A janela a ser arrastada empurra uma borda por onde pode atravessar como esqueleto.
    Pushed { window: isize, side: Side, injected: bool },
}

/// Largura e altura da janela em milésimos do ecrã dela, e o título.
pub struct Skeleton {
    pub size: (u16, u16),
    pub title: String,
}

/// `None`: este sistema não é origem. No GNOME só chegam acontecimentos com a extensão ligada.
#[cfg(all(target_os = "linux", not(test)))]
pub fn start() -> Option<tokio::sync::mpsc::UnboundedReceiver<Moved>> {
    Some(super::linux::start())
}

/// `None`: este sistema não é origem.
#[cfg(all(windows, not(test)))]
pub fn start() -> Option<tokio::sync::mpsc::UnboundedReceiver<Moved>> {
    Some(super::windows::start())
}

#[cfg(test)]
pub use other::{LIFTED, POINTED, PUT, RESIZED};
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
pub use other::{Mark, Target, fetch, lift_cancel, lifts, picture, put, skeleton, start, targets};

/// Sem origem. Os ensaios usam uma janela a fingir.
#[cfg(any(test, not(any(windows, target_os = "linux"))))]
mod other {
    use tokio::sync::mpsc::UnboundedReceiver;

    use super::Moved;
    use crate::appwindow::origin::Gesture;
    use crate::input::Act;
    use crate::wire::frames::Side;

    pub struct Picture {
        pub title: String,
        pub width: u32,
        pub height: u32,
        /// Linha do GStreamer que apanha só esta janela.
        pub element: String,
    }

    pub fn start() -> Option<UnboundedReceiver<Moved>> {
        None
    }

    pub fn picture(_window: isize) -> Option<Picture> {
        cfg!(test).then(|| Picture { title: "Notas".into(), width: 800, height: 600, element: String::new() })
    }

    pub fn targets(_sides: impl IntoIterator<Item = Side>) {}

    pub fn lifts(_sides: impl IntoIterator<Item = Side>) {}

    pub fn skeleton(_window: isize) -> Option<super::Skeleton> {
        cfg!(test).then(|| super::Skeleton { size: (500, 500), title: "Notas".into() })
    }

    #[cfg(test)]
    thread_local!(pub static LIFTED: std::cell::Cell<u32> = Default::default());

    pub fn lift_cancel(_window: isize) {
        #[cfg(test)]
        LIFTED.set(LIFTED.get() + 1);
    }

    #[cfg(test)]
    thread_local!(pub static PUT: std::cell::Cell<isize> = Default::default());

    /// Largada de volta em casa: a janela vai para onde está o ponteiro.
    pub fn put(_window: isize) {
        #[cfg(test)]
        PUT.set(_window);
    }

    /// A janela atravessou e foi largada: o sistema passa a apanhá-la.
    pub fn fetch(window: isize) -> Option<Moved> {
        cfg!(test).then(|| Moved::Dropped { window, sides: vec![], injected: false })
    }

    // Os tamanhos pedidos às janelas, para os ensaios (correm todos numa só linha de execução).
    #[cfg(test)]
    thread_local!(pub static RESIZED: std::cell::RefCell<Vec<(u16, u16)>> = Default::default());

    #[cfg(test)]
    thread_local!(pub static POINTED: std::cell::RefCell<Vec<(f64, f64)>> = Default::default());

    pub struct Target;

    impl Target {
        pub fn new(_window: isize) -> Target {
            Target
        }

        pub fn take(&mut self, gesture: Gesture) -> Option<Act> {
            match gesture {
                Gesture::Point(x, y) => {
                    #[cfg(test)]
                    POINTED.with_borrow_mut(|points| points.push((x, y)));
                    #[cfg(not(test))]
                    let _ = (x, y);
                    None
                }
                Gesture::Button(code, down) => Some(Act::Button(code, down)),
                Gesture::Scroll(dx, dy) => Some(Act::Scroll(dx, dy)),
                Gesture::Key(code, down) => Some(Act::Key(code, down)),
                Gesture::Held => Some(Act::Scroll(0, 0)),
            }
        }

        pub fn release(&mut self) {}

        pub fn borrow(&mut self) {}

        pub fn give_back(&mut self) {}

        pub fn resize(&mut self, width: u16, height: u16) {
            #[cfg(test)]
            RESIZED.with_borrow_mut(|sizes| sizes.push((width, height)));
            #[cfg(not(test))]
            let _ = (width, height);
        }
    }

    pub struct Mark;

    impl Mark {
        pub fn new(_window: isize, _name: &str) -> Mark {
            Mark
        }
    }
}
