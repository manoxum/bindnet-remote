//! O serviço que lança o ajudante em cada pedido: cria-se antes de gravar uma chave, e arranca depois.
use std::path::Path;
use std::process::Command;

use crate::windows::system::system_folder;
use crate::windows::{Result, service};

fn sc(arguments: &[&str]) -> bool {
    Command::new(system_folder().join("sc.exe")).args(arguments).output().is_ok_and(|done| done.status.success())
}

/// Grava com o serviço já criado: sem ele, uma chave ficava autorizada depois de se dizer que falhou.
pub fn with_service(exe: &Path, keep: impl FnOnce() -> Result) -> Result {
    created_first(|| create(exe), keep, remove)?;
    // Já a correr não é falha.
    sc(&["start", service::NAME]);
    Ok(())
}

/// `create` diz se o criou agora: só esse se desfaz quando não se consegue gravar.
fn created_first(create: impl FnOnce() -> Result<bool>, keep: impl FnOnce() -> Result, undo: impl FnOnce()) -> Result {
    let fresh = create()?;
    keep().inspect_err(|_| {
        if fresh {
            undo();
        }
    })
}

fn create(exe: &Path) -> Result<bool> {
    if sc(&["query", service::NAME]) {
        return Ok(false);
    }
    let command = format!("\"{}\" service", exe.display());
    let made = sc(&["create", service::NAME, "binPath=", &command, "start=", "auto", "obj=", "LocalSystem"]);
    made.then_some(true).ok_or_else(|| "não foi possível criar o serviço; nada ficou autorizado".into())
}

pub fn remove() {
    sc(&["stop", service::NAME]);
    sc(&["delete", service::NAME]);
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn nothing_is_kept_without_the_service() {
        let (kept, undone) = (Cell::new(0), Cell::new(0));
        let run = |made: Result<bool>, saved: Result| {
            let keep = || {
                kept.set(kept.get() + 1);
                saved
            };
            created_first(|| made, keep, || undone.set(undone.get() + 1)).is_ok()
        };
        assert!(!run(Err("não".into()), Ok(())));
        assert_eq!((kept.get(), undone.get()), (0, 0));
        assert!(!run(Ok(false), Err("não".into())));
        assert_eq!((kept.get(), undone.get()), (1, 0), "o que já lá estava serve a outros");
        assert!(!run(Ok(true), Err("não".into())));
        assert!(run(Ok(true), Ok(())));
        assert_eq!((kept.get(), undone.get()), (3, 1));
    }
}
