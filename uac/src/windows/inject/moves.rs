//! O rato de quem controla pela borda é injetado por outro ajudante, e não é ninguém sentado a este computador. Esse diz aqui
//! quando o moveu, e o do PIN lê. Só conta o movimento: um clique ou uma tecla de longe também estragavam o que se escrevesse.
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MapViewOfFile, PAGE_READWRITE};

use super::local::{SLACK, newer};
use crate::windows::Result;
use crate::windows::system::{Handle, failed, wide};

/// Só o SYSTEM: quem pudesse escrever aqui escondia uma pessoa.
const CLOSED: &str = "O:SYD:P(A;;GA;;;SY)";

/// As horas do Windows; zero: nunca.
#[derive(Default)]
#[repr(C)]
pub struct Moves {
    moved: AtomicU32,
    /// A última entrada que não foi um desses movimentos.
    other: AtomicU32,
}

impl Moves {
    /// Antes de injetar, com a última entrada que o Windows conhece: o que é daqui não pode esconder o que já era de outro.
    pub fn before(&self, last: Option<u32>, now: u32) {
        let moved = self.moved.load(Ordering::Acquire);
        if moved == 0 || last.is_none_or(|last| newer(last, moved.wrapping_add(SLACK))) {
            self.other.store(last.unwrap_or(now).max(1), Ordering::Release);
        }
        // Já, e não só no fim: o outro ajudante pode estar a olhar a meio.
        self.moved.store(now.max(1), Ordering::Release);
    }

    /// Depois de injetar.
    pub fn after(&self, moving: bool, now: u32) {
        if !moving {
            self.other.store(now.max(1), Ordering::Release);
        }
        self.moved.store(now.max(1), Ordering::Release);
    }

    /// A última entrada que não foi um movimento de longe.
    pub fn without(&self, last: u32) -> u32 {
        let moved = self.moved.load(Ordering::Acquire);
        if moved == 0 || newer(last, moved.wrapping_add(SLACK)) { last } else { self.other.load(Ordering::Acquire) }
    }
}

/// O mesmo para todos os ajudantes desta sessão.
pub fn shared(session: u32) -> Result<&'static Moves> {
    named(&format!(r"Global\BindnetUacMoves{session}"), CLOSED)
}

fn named(name: &str, rules: &str) -> Result<&'static Moves> {
    let (name, rules) = (wide(name), wide(rules));
    // SAFETY: textos terminados em zero; o descritor vive até a memória estar criada, e liberta-se. A vista fica aberta até o
    // processo sair, nasce a zeros, e só se lhe toca por inteiros atómicos.
    unsafe {
        let mut rule = std::ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(rules.as_ptr(), 1, &mut rule, std::ptr::null_mut()) == 0 {
            return Err(failed("permissões da memória comum"));
        }
        let about = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: rule, bInheritHandle: 0 };
        let map = CreateFileMappingW(INVALID_HANDLE_VALUE, &about, PAGE_READWRITE, 0, size_of::<Moves>() as u32, name.as_ptr());
        let made = if map.is_null() { Err(failed("criar a memória comum")) } else { Ok(Handle(map)) };
        LocalFree(rule.cast());
        let map = made?;
        let view = MapViewOfFile(map.0, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, size_of::<Moves>()).Value;
        let moves = view.cast::<Moves>().as_ref().ok_or_else(|| failed("abrir a memória comum"))?;
        // Fechado o último identificador, o nome acabava, e o outro ajudante abria uma memória só dele.
        std::mem::forget(map);
        Ok(moves)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_move_is_nobody_and_hides_nobody() {
        let moves = Moves::default();
        assert_eq!(moves.without(700), 700, "ninguém disse nada");
        moves.before(Some(700), 1000);
        assert_eq!(moves.without(1000), 700, "a meio de injetar");
        moves.after(true, 1016);
        assert_eq!(moves.without(1016 + SLACK), 700);
        assert_eq!(moves.without(1017 + SLACK), 1017 + SLACK, "veio de outro lado");
        moves.before(Some(1500), 1600);
        moves.after(true, 1600);
        assert_eq!(moves.without(1600), 1500, "a pessoa não ficou escondida");
        moves.before(None, 1700);
        assert_eq!(moves.without(1700), 1700, "não se sabendo, houve alguém");
    }

    #[test]
    fn a_remote_click_or_key_still_counts() {
        let moves = Moves::default();
        moves.before(Some(700), 1000);
        moves.after(false, 1016);
        moves.before(Some(1016), 1024);
        moves.after(true, 1024);
        assert_eq!(moves.without(1024), 1016);
    }

    /// Duas vistas do mesmo nome, como em dois processos; o nome é de quem corre os testes.
    #[test]
    fn both_see_the_same() {
        let name = format!(r"Local\bindnet-uac-ensaio-{}-moves", std::process::id());
        let open = || named(&name, "D:P(A;;GA;;;OW)").unwrap();
        let (writes, reads) = (open(), open());
        assert!(!std::ptr::eq(writes, reads));
        writes.before(Some(700), 1000);
        assert_eq!(reads.without(1000), 700);
    }
}
