//! O fio do disco: recebe as molduras de ficheiros por ordem e trata-as longe do fio do controle.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, mpsc};

use crate::link::Link;

/// O que pode esperar pelo disco. Quem respeita as janelas do envio nunca lá chega; o resto
/// deita-se fora em vez de encher a memória.
const WAITING: usize = 32 << 20;

pub type Work = Box<dyn Fn(&Arc<Link>, u8, &[u8]) + Send>;

type Job = (Arc<Link>, u8, Vec<u8>);

/// Um fio por recetor, criado só quando chega o primeiro ficheiro e acabado com ele.
#[derive(Default)]
pub struct Disk {
    queue: OnceLock<mpsc::Sender<Job>>,
    waiting: Arc<AtomicUsize>,
    #[cfg(test)]
    inline: bool,
}

impl Disk {
    #[cfg(test)]
    pub fn inline() -> Disk {
        Disk { inline: true, ..Disk::default() }
    }

    /// Nunca espera: só copia a moldura para a fila.
    pub fn run(&self, from: &Arc<Link>, kind: u8, data: &[u8], work: impl FnOnce() -> Work) {
        #[cfg(test)]
        if self.inline {
            return work()(from, kind, data);
        }
        if self.waiting.load(Ordering::Relaxed) + data.len() > WAITING {
            return;
        }
        let queue = self.queue.get_or_init(|| {
            let (send, jobs) = mpsc::channel::<Job>();
            let (work, waiting) = (work(), self.waiting.clone());
            std::thread::spawn(move || {
                for (from, kind, data) in jobs {
                    work(&from, kind, &data);
                    waiting.fetch_sub(data.len(), Ordering::Relaxed);
                }
            });
            send
        });
        self.waiting.fetch_add(data.len(), Ordering::Relaxed);
        // O fio só acaba antes se uma gravação rebentou.
        let _ = queue.send((from.clone(), kind, data.to_vec()));
    }
}
