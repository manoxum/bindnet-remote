use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::sync::mpsc::UnboundedSender;

use super::awake::Awake;
use super::gestures::Gestures;
use super::{displays, permit};
use crate::input::{Act, Extension, Input};

/// De quanto em quanto tempo se vê se a autorização foi dada ou retirada.
const CHECK: Duration = Duration::from_secs(2);
const REFUSED: &str = "o macOS recusou o gesto";

#[derive(Default)]
pub struct Host {
    gestures: Mutex<Gestures>,
    /// `Some` enquanto alguém pode usar este computador.
    open: Mutex<Option<Awake>>,
}

impl Host {
    pub fn new(_: PathBuf) -> Host {
        // Liga este programa ao servidor gráfico: sem isto, a captura do ecrã abortava.
        displays::main();
        Host::default()
    }

    /// Sem autorizações, abre-se logo que haja acordo, para o pedido aparecer a quem o aceitou.
    pub fn allowed(&self, screen: bool) -> bool {
        permit::accessibility() && (!screen || permit::screen() || permit::asked_screen())
    }

    pub async fn open(&self, screen: bool) -> Result<()> {
        *self.open.lock().unwrap() = Some(Awake::hold());
        // Só o rato e o teclado são precisos para controlar; a imagem avisa por si.
        if screen && !permit::screen() {
            permit::ask_screen();
        }
        if !permit::accessibility() {
            permit::ask_accessibility();
            bail!(permit::NO_ACCESSIBILITY);
        }
        Ok(())
    }

    pub fn close(&self) {
        *self.open.lock().unwrap() = None;
    }

    pub async fn extension(&self, _: &str, _: crate::input::span::Wanted) -> Result<Arc<Extension>> {
        Extension::open(std::path::Path::new("")).await.map(Arc::new)
    }

    pub async fn move_extension(&self, _: &str, _: crate::input::span::Wanted) {}
    pub async fn keep_monitors(&self, _: &[String]) {}
    pub async fn drop_monitor(&self, _: &str) {}

    /// Conta quando a autorização chega ou é retirada: o macOS não avisa.
    pub async fn watch(self: Arc<Self>, problems: UnboundedSender<Input>) {
        let mut before = permit::accessibility();
        while !problems.is_closed() {
            tokio::time::sleep(CHECK).await;
            if self.open.lock().unwrap().is_none() {
                before = permit::accessibility();
                continue;
            }
            let now = permit::accessibility();
            if now != before {
                before = now;
                let text = if now { String::new() } else { format!("Este computador não pode ser controlado: {}.", permit::NO_ACCESSIBILITY) };
                let _ = problems.send(Input::Problem(text));
            }
        }
    }

    pub async fn act(&self, act: Act) -> Result<()> {
        self.gestures.lock().unwrap().act(act).context(REFUSED)
    }
}

impl Drop for Host {
    /// O programa vai sair: nada pode ficar premido.
    fn drop(&mut self) {
        self.gestures.get_mut().unwrap_or_else(|poisoned| poisoned.into_inner()).release();
    }
}
