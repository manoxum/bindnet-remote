//! Área de transferência de ficheiros: a lista do que se copiou e onde fica o que chega.
use std::path::PathBuf;

pub mod downloads;
pub mod manifest;
pub mod room;
pub mod scan;
pub mod store;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod uris;

#[cfg(test)]
pub use fake::{COPIED_FILES, PASTED_FILES, UNREADABLE, read_any, write};
#[cfg(all(target_os = "linux", not(test)))]
pub use linux::{read_any, write};
#[cfg(all(target_os = "macos", not(test)))]
pub use mac::{read_any, write};
#[cfg(all(windows, not(test)))]
pub use windows::{read_any, write};

#[cfg(target_os = "linux")]
#[cfg_attr(test, allow(dead_code))]
mod linux;
#[cfg(windows)]
#[cfg_attr(test, allow(dead_code))]
mod windows;

/// O que está copiado: ficheiros têm precedência sobre o texto com os caminhos deles.
#[derive(Clone, Debug, PartialEq)]
pub enum Copied {
    Files(Vec<PathBuf>),
    Text(String),
    /// Outra coisa (uma imagem, vazia), pelo que o sistema diz dela: serve só para ver se mudou.
    Other(String),
}

/// No macOS ainda não há ficheiros: não se anuncia e fica só o texto.
#[cfg(all(target_os = "macos", not(test)))]
mod mac {
    pub async fn read_any() -> Option<super::Copied> {
        Some(crate::clipboard::read().await.map_or_else(|| super::Copied::Other(String::new()), super::Copied::Text))
    }

    pub async fn write(_: &[std::path::PathBuf]) {}
}

/// Os testes não tocam no que a pessoa copiou.
#[cfg(test)]
mod fake {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use super::Copied;

    thread_local! {
        pub static COPIED_FILES: RefCell<Vec<PathBuf>> = const { RefCell::new(vec![]) };
        pub static PASTED_FILES: RefCell<Vec<Vec<PathBuf>>> = const { RefCell::new(vec![]) };
        /// A leitura falha, como quando a ferramenta do sistema não responde.
        pub static UNREADABLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub async fn read_any() -> Option<Copied> {
        if UNREADABLE.get() {
            return None;
        }
        let files = COPIED_FILES.with_borrow(Vec::clone);
        if !files.is_empty() {
            return Some(Copied::Files(files));
        }
        Some(crate::clipboard::read().await.map_or_else(|| Copied::Other(String::new()), Copied::Text))
    }

    pub async fn write(paths: &[PathBuf]) {
        PASTED_FILES.with_borrow_mut(|all| all.push(paths.to_vec()));
    }
}
