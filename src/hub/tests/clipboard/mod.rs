//! Copiar ficheiros atravessando a borda, com uma área de transferência a fingir.
use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::time::sleep;

use super::*;
use crate::clipboard::COPIED;
use crate::clipboard::files::{COPIED_FILES, PASTED_FILES, store};
use crate::wire::messages::{Clip, FileNotice};

mod capture;
mod chain;
mod pictures;
mod refusals;
mod shared;

/// Uma pasta com um ficheiro de vários blocos, outro vazio e uma pasta vazia.
struct Tree(PathBuf);

impl Tree {
    fn new(name: &str) -> Tree {
        let dir = std::env::temp_dir().join(format!("bindnet-clip-{}-{name}", std::process::id()));
        std::fs::create_dir_all(dir.join("copiar/vazia")).unwrap();
        std::fs::write(dir.join("copiar/grande"), big()).unwrap();
        std::fs::write(dir.join("copiar/nada"), "").unwrap();
        Tree(dir)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn big() -> Vec<u8> {
    (0..300_000u32).map(|at| at as u8).collect()
}

/// Os testes guardam numa pasta sua.
fn stores_in(computer: &Computer, dir: PathBuf) {
    let _ = computer.events.send(Event::Look(Box::new(move |hub| {
        hub.peers[ID].clip.inbound.move_to(&dir);
        hub.dir = dir;
    })));
}

/// `a` controla `b`, que guarda em `dir` (e `a` em `dir/a`); espera pelos HELLO.
async fn ready(dir: &Path, mode: (&str, &str)) -> (Computer, Computer) {
    let (a, b) = pair(mode).await;
    stores_in(&a, dir.join("a"));
    stores_in(&b, dir.to_path_buf());
    settle().await;
    (a, b)
}

async fn pasted() -> Option<Vec<PathBuf>> {
    for _ in 0..100 {
        if let Some(done) = PASTED_FILES.with_borrow(|all| all.last().cloned()) {
            return Some(done);
        }
        sleep(Duration::from_millis(20)).await;
    }
    None
}

fn cross(a: &Computer) {
    a.input(Input::Activated { side: Side::Right, x: 2000.0, y: 500.0 });
}

#[tokio::test]
async fn a_folder_crosses_with_the_mouse() {
    let tree = Tree::new("ida");
    let (a, _b) = ready(&tree.0, ("send", "receive")).await;
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    cross(&a);
    let done = pasted().await.expect("chegou à área de transferência");
    assert_eq!(done.len(), 1);
    assert!(done[0].starts_with(store::of_node(&tree.0, ID)), "{done:?}");
    assert_eq!(std::fs::read(done[0].join("grande")).unwrap(), big());
    assert_eq!(std::fs::read(done[0].join("nada")).unwrap(), b"");
    assert!(done[0].join("vazia").is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&done[0]), mode(&done[0].join("grande"))), (0o700, 0o600));
    }
}

#[tokio::test]
async fn the_way_back_asks_and_brings_them() {
    let tree = Tree::new("volta");
    // `a` guarda o que pede ao voltar; `b` não o pode mandar sem se lhe pedir.
    let (a, _b) = pair(("send", "receive")).await;
    stores_in(&a, tree.0.clone());
    settle().await;
    COPIED.set(String::new());
    cross(&a);
    settle().await;
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    a.input(Input::Motion(-400.0, 0.0));
    let done = pasted().await.expect("veio de volta");
    assert_eq!(std::fs::read(done[0].join("grande")).unwrap(), big());
}

#[tokio::test]
async fn what_came_from_there_does_not_go_back() {
    let tree = Tree::new("eco");
    let (a, _b) = ready(&tree.0, ("both", "both")).await;
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    cross(&a);
    let done = pasted().await.unwrap();
    COPIED_FILES.set(done.clone());
    PASTED_FILES.with_borrow_mut(Vec::clear);
    // De volta, `a` pede; `b` tem copiado o que veio de `a` e não o devolve.
    a.input(Input::Motion(-400.0, 0.0));
    sleep(Duration::from_millis(400)).await;
    assert_eq!(PASTED_FILES.with_borrow(Vec::len), 0);
    assert!(done[0].join("grande").exists());
}
