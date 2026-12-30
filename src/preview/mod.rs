//! A miniatura do que se arrasta para outro computador (a do ficheiro, ou o ícone da aplicação da
//! janela): pequena, em píxeis RGBA sem comprimir, para nenhum lado ter de descodificar o que veio
//! do outro.
use std::path::PathBuf;
use std::time::Duration;

#[cfg(all(target_os = "linux", not(test)))]
mod linux;
#[cfg(any(target_os = "linux", test))]
mod png;
#[cfg(all(windows, not(test)))]
mod windows;

#[cfg(any(target_os = "linux", test))]
pub use png::base64;

/// O maior lado, em píxeis: 36 KB no pior caso.
pub const MAX: u16 = 96;
/// Um disco ou um programa que não responde não fica a segurar nada.
const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub width: u16,
    pub height: u16,
    pub rgba: Vec<u8>,
}

pub enum Source {
    /// O primeiro ficheiro do que se arrasta.
    File(PathBuf),
    /// A janela cuja aplicação dá o ícone.
    Window(isize),
}

impl Preview {
    pub fn write(&self) -> Vec<u8> {
        [&self.width.to_be_bytes()[..], &self.height.to_be_bytes(), &self.rgba].concat()
    }

    /// O que veio da rede: `None` se o tamanho não bate certo.
    pub fn read(data: &[u8]) -> Option<Preview> {
        let (size, rgba) = data.split_first_chunk::<4>()?;
        let (width, height) = (u16::from_be_bytes([size[0], size[1]]), u16::from_be_bytes([size[2], size[3]]));
        let fits = (1..=MAX).contains(&width) && (1..=MAX).contains(&height) && rgba.len() == usize::from(width) * usize::from(height) * 4;
        fits.then(|| Preview { width, height, rgba: rgba.to_vec() })
    }
}

/// `None`: não há miniatura, e fica o ícone que o destino conhece pelo nome.
pub async fn of(source: Source) -> Option<Preview> {
    #[cfg(all(target_os = "linux", not(test)))]
    let made = linux::of(source);
    #[cfg(all(windows, not(test)))]
    let made = async { tokio::task::spawn_blocking(move || windows::of(source)).await.ok().flatten() };
    #[cfg(any(test, not(any(windows, target_os = "linux"))))]
    let made = async {
        let _ = source;
        cfg!(test).then(|| Preview { width: 1, height: 1, rgba: vec![9; 4] })
    };
    tokio::time::timeout(PATIENCE, made).await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_from_the_network_must_match_its_size() {
        let small = Preview { width: 2, height: 1, rgba: vec![1; 8] };
        assert_eq!(Preview::read(&small.write()), Some(small.clone()));
        let mut bad = small.write();
        bad.pop();
        assert_eq!(Preview::read(&bad), None);
        assert_eq!(Preview::read(&Preview { width: MAX + 1, height: 1, rgba: vec![0; 4 * 97] }.write()), None);
        assert_eq!(Preview::read(&[0, 0, 0, 0]), None);
    }
}
