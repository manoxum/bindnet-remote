//! Área de transferência em texto; as imagens em `image` e os ficheiros em `files`.
pub mod files;
pub mod image;
#[cfg_attr(test, allow(dead_code))]
pub mod watch;
#[cfg(test)]
pub use fake::{COPIED, PASTED, SECRET, read, secret, write};
#[cfg(all(target_os = "linux", not(test)))]
pub use linux::{read, secret, write};
#[cfg(all(target_os = "macos", not(test)))]
pub use mac::{read, secret, write};
#[cfg(all(windows, not(test)))]
pub use windows::{read, secret, write};

/// O agente está a usar a área de transferência para escrever: não é uma cópia da pessoa.
pub fn lent() -> bool {
    #[cfg(target_os = "linux")]
    return linux::lent();
    #[cfg(not(target_os = "linux"))]
    false
}

#[cfg(target_os = "linux")]
#[cfg_attr(test, allow(dead_code))]
pub mod linux;
#[cfg(target_os = "macos")]
#[cfg_attr(test, allow(dead_code))]
mod mac;
#[cfg(windows)]
#[cfg_attr(test, allow(dead_code))]
mod windows;

/// Os testes não tocam no que a pessoa copiou.
#[cfg(test)]
mod fake {
    use std::cell::RefCell;

    thread_local! {
        pub static COPIED: RefCell<String> = const { RefCell::new(String::new()) };
        pub static SECRET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        pub static PASTED: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    }

    pub async fn secret() -> bool {
        SECRET.get()
    }

    pub async fn read() -> Option<String> {
        Some(COPIED.with_borrow(String::clone)).filter(|text| !text.is_empty())
    }

    pub async fn write(text: &str) {
        COPIED.set(text.into());
        PASTED.with_borrow_mut(|all| all.push(text.into()));
    }
}
