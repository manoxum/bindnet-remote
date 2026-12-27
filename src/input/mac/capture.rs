use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::time::interval;

use super::watch::{Watch, attach};
use super::{permit, tap};
use crate::input::{Grab, Input};

/// Os monitores e as autorizações mudam sem aviso.
const CHECK: Duration = Duration::from_secs(2);

/// Aconteça o que acontecer a este programa, o rato fica com a pessoa.
struct Attached;

impl Drop for Attached {
    fn drop(&mut self) {
        attach(true);
    }
}

pub async fn capture(mut requests: UnboundedReceiver<Grab>, inputs: UnboundedSender<Input>) {
    let _attached = Attached;
    let watch = Arc::new(Mutex::new(Watch::new(inputs)));
    let (mut check, mut told) = (interval(CHECK), false);
    loop {
        tokio::select! {
            request = requests.recv() => match request {
                Some(request) => watch.lock().unwrap().apply(request),
                None => return,
            },
            _ = check.tick() => {}
        }
        let mut now = watch.lock().unwrap();
        now.look();
        // Só com bordas em uso é que os gestos passam por aqui.
        if now.running || now.edges.is_empty() {
            continue;
        }
        if permit::accessibility() {
            now.running = true;
            if std::mem::take(&mut told) {
                let _ = now.inputs.send(Input::Problem(String::new()));
            }
            let watch = watch.clone();
            std::thread::spawn(move || {
                if !tap::run(watch.clone()) {
                    tap::refused(&watch);
                }
                watch.lock().unwrap().stopped();
            });
        } else if !std::mem::replace(&mut told, true) {
            permit::ask_accessibility();
            let _ = now.inputs.send(Input::Problem(format!("Não é possível levar o rato e o teclado para outro nó: {}.", permit::NO_ACCESSIBILITY)));
        }
    }
}
