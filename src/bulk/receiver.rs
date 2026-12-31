use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use super::disk::Disk;
use super::pace::MIN;
use crate::link::{Link, Set};
use crate::wire::frames::{self, ACK, ANSWER, CHUNK, END};
use crate::wire::messages::{FileNotice, encode};

/// Onde se guarda um ficheiro que chega. Largá-lo sem `finish` deita fora o que chegou.
pub trait Target: Send {
    fn write_at(&mut self, data: &[u8], offset: u64) -> std::io::Result<()>;
    fn finish(self: Box<Self>) -> std::io::Result<()>;
}

pub(super) type Open = Box<dyn Fn(&FileNotice) -> Result<Box<dyn Target>, String> + Send + Sync>;

struct Incoming {
    target: Option<Box<dyn Target>>,
    size: u64,
    received: HashSet<u64>,
    total: u64,
}

/// Guarda o que o outro nó envia. `open` decide se aceita: o erro é a recusa que ele vê.
/// Tudo o que toca no disco corre num fio próprio: um disco lento não atrasa o controle.
pub struct Receiver {
    core: Arc<Core>,
    disk: Disk,
}

struct Core {
    links: Arc<Set>,
    open: Open,
    now: Mutex<Option<(u32, Incoming)>>,
}

const CANNOT_SAVE: &str = "o outro computador não conseguiu guardar o ficheiro";

impl Receiver {
    pub fn new(links: Arc<Set>, open: Open) -> Receiver {
        Receiver { core: Arc::new(Core { links, open, now: Mutex::new(None) }), disk: Disk::default() }
    }

    /// Grava no fio de quem chama: os ensaios com o relógio parado não esperam por outro fio.
    #[cfg(test)]
    pub fn inline(links: Arc<Set>, open: Open) -> Receiver {
        Receiver { disk: Disk::inline(), ..Receiver::new(links, open) }
    }

    /// Trata OFFER, CHUNK e END; `from` é o canal por onde chegou, que leva a confirmação.
    pub fn receive(&self, from: &Arc<Link>, kind: u8, data: &[u8]) {
        let core = &self.core;
        self.disk.run(from, kind, data, || {
            let core = core.clone();
            Box::new(move |from: &Arc<Link>, kind, data: &[u8]| core.receive(from, kind, data))
        });
    }

    /// Está a chegar um ficheiro. Nunca espera pelo disco: trancado é porque está a gravar.
    pub fn busy(&self) -> bool {
        self.core.now.try_lock().map_or(true, |now| now.as_ref().is_some_and(|(_, file)| file.target.is_some()))
    }
}

impl Core {
    fn tell(&self, kind: u8, id: u32, error: &str) {
        self.links.send(kind, encode(&FileNotice { id, error: error.into(), ..FileNotice::default() }));
    }

    fn receive(&self, from: &Link, kind: u8, data: &[u8]) {
        let mut now = self.now.lock().unwrap();
        if kind == CHUNK {
            return self.chunk(&mut now, from, data);
        }
        let Ok(notice) = serde_json::from_slice::<FileNotice>(data) else { return };
        let same = now.as_ref().is_some_and(|(id, _)| *id == notice.id);
        if kind == END {
            if same {
                *now = None;
            }
            return;
        }
        // Um pedido repetido é só para responder outra vez.
        if !same {
            *now = None;
            match (self.open)(&notice) {
                Ok(target) => *now = Some((notice.id, Incoming { target: Some(target), size: notice.size, received: HashSet::new(), total: 0 })),
                Err(problem) => {
                    eprintln!("um envio recebido foi recusado: {problem}");
                    return self.tell(ANSWER, notice.id, &problem);
                }
            }
        }
        self.tell(ANSWER, notice.id, "");
    }

    fn chunk(&self, now: &mut Option<(u32, Incoming)>, from: &Link, frame: &[u8]) {
        let (Some((id, offset, data)), Some((current, file))) = (frames::read_chunk(frame), now.as_mut()) else { return };
        let size = data.len() as u64;
        let Some(end) = offset.checked_add(size).filter(|end| *end <= file.size) else { return };
        // Quem envia nunca parte abaixo de MIN, salvo no fim do ficheiro: blocos de um byte
        // só serviam para encher a memória com as posições já recebidas.
        if id != *current || size == 0 || (size < MIN as u64 && end != file.size) {
            return;
        }
        // Um bloco repetido (a confirmação perdeu-se com o canal) só se confirma outra vez.
        if file.received.insert(offset) {
            file.total += size;
            let last = file.total >= file.size;
            let saved = match file.target.as_mut() {
                Some(target) => target.write_at(data, offset),
                None => return,
            };
            let saved = if last && saved.is_ok() { file.target.take().unwrap().finish() } else { saved };
            // O último bloco só se confirma com o ficheiro guardado: é o que diz que chegou.
            if saved.is_err() {
                *now = None;
                return self.tell(END, id, CANNOT_SAVE);
            }
        }
        from.send(ACK, frames::chunk(id, offset, &[]));
    }
}

#[cfg(test)]
#[path = "receiver/tests.rs"]
mod tests;
