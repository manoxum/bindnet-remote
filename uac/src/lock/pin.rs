//! O PIN em memória: num só sítio, que se apaga ao largar, e sem forma de o imprimir.
use std::ptr::write_volatile;
use std::sync::atomic::{Ordering, compiler_fence};

const SHORTEST: usize = 4;
const LONGEST: usize = 32;
/// O comprimento e os algarismos, com zeros até ao fim.
pub(super) const SIZE: usize = 1 + LONGEST;

/// Fora da pilha, para que mudar de dono não deixe cópias.
pub(super) struct Wiped<const N: usize>(pub Box<[u8; N]>);

impl<const N: usize> Wiped<N> {
    pub fn new() -> Self {
        Self(Box::new([0; N]))
    }
}

impl<const N: usize> Drop for Wiped<N> {
    fn drop(&mut self) {
        for byte in self.0.iter_mut() {
            // SAFETY: é uma referência válida; volátil para o compilador não tirar a escrita.
            unsafe { write_volatile(byte, 0) };
        }
        compiler_fence(Ordering::SeqCst);
    }
}

/// Só algarismos: uma senha fica de fora.
pub struct Pin(pub(super) Wiped<SIZE>);

impl Pin {
    /// `None` se não puder ser um PIN. O texto de quem chama é ele que o apaga.
    pub fn typed(digits: &[u8]) -> Option<Self> {
        if !(SHORTEST..=LONGEST).contains(&digits.len()) || !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let mut all = Wiped::new();
        all.0[0] = u8::try_from(digits.len()).ok()?;
        all.0[1..=digits.len()].copy_from_slice(digits);
        Some(Self(all))
    }

    /// O que se decifrou. O que vem depois do fim tem de ser zeros: cada PIN escreve-se de uma só maneira.
    pub(super) fn read(body: &[u8]) -> Option<Self> {
        let (length, rest) = body.split_first()?;
        let (digits, padding) = rest.split_at_checked(usize::from(*length))?;
        if body.len() != SIZE || padding.iter().any(|byte| *byte != 0) {
            return None;
        }
        Self::typed(digits)
    }

    pub fn digits(&self) -> &[u8] {
        &self.0.0[1..=usize::from(self.0.0[0])]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_is_written_in_one_way_only() {
        let good = Pin::typed(b"2580").unwrap();
        assert_eq!(Pin::read(good.0.0.as_slice()).unwrap().digits(), b"2580");
        let with = |at: usize, byte: u8| {
            let mut all = *good.0.0;
            all[at] = byte;
            Pin::read(&all).is_none()
        };
        // Comprimento a mais, a menos ou impossível; letra; resto por limpar.
        assert!(with(0, 5) && with(0, 3) && with(0, 0) && with(0, 33) && with(0, 255) && with(1, b'a') && with(5, 1) && with(32, b'0'));
        assert!(Pin::read(&good.0.0[..32]).is_none() && Pin::read(&[]).is_none());
    }
}
