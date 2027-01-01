//! Recebe um lote. Corre no fio de quem lê o canal: decide quem pode sem perguntar ao centro.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;

use super::super::Event;
use super::shared::agreed;
use super::{ASKED, News};
use crate::bulk::Target;
use crate::clipboard::files::manifest::MAX_LIST;
use crate::clipboard::files::store;
use crate::ipc::Node;
use crate::link::Set;
use crate::wire::messages::{Abilities, Clip, FileNotice};

mod batch;
mod picture;
mod progress;
mod publish;
mod targets;

use batch::Batch;
pub use publish::{Whole, keep_at, publish};

/// Quanto vale o lote pedido ao largar a referência (três vezes isto).
const EXPECTED: Duration = Duration::from_secs(10);
pub(super) const REFUSED: &str = "o outro computador não aceita estes ficheiros";

#[derive(Default)]
struct Inner {
    /// O interruptor «Copiar e colar ficheiros».
    allowed: bool,
    /// «Copiar e colar juntos», que também leva a imagem copiada.
    images: bool,
    /// Os gestos dele valem aqui: pode oferecer sem se lhe pedir.
    drives: bool,
    /// Cada cópia dele chega sem se pedir (ver `shared`).
    shares: bool,
    /// O ecrã dele está aberto aqui: a imagem que copiar lá chega sem se pedir.
    viewing: bool,
    asked: Option<Instant>,
    /// O lote que se pediu ao largar a referência, quando, e se exige que o nó ainda mande aqui.
    expected: Option<(u32, Instant, bool)>,
    /// Um de copiar e colar, um largado na borda e um que atravessou: nenhum deita fora o outro.
    batches: [Option<Batch>; 3],
}

pub struct Inbound {
    node: String,
    links: Arc<Set>,
    dir: Mutex<PathBuf>,
    events: UnboundedSender<Event>,
    inner: Mutex<Inner>,
}

impl Inbound {
    pub fn new(node: &str, dir: &Path, links: Arc<Set>, events: UnboundedSender<Event>) -> Inbound {
        Inbound { node: node.into(), links, dir: Mutex::new(dir.into()), events, inner: Mutex::default() }
    }

    pub fn agree(&self, node: &Node) {
        let allowed = node.clipboard_files && !node.mobile && Abilities::MINE.copies_files;
        if !allowed {
            self.revoke();
        }
        let mut inner = self.inner.lock().unwrap();
        (inner.allowed, inner.drives, inner.shares) = (allowed, node.drives_me(), agreed(node));
        inner.images = node.clipboard && !node.mobile && Abilities::MINE.copies_images;
    }

    pub fn viewing(&self, on: bool) {
        self.inner.lock().unwrap().viewing = on;
    }

    pub fn ask(&self) {
        self.inner.lock().unwrap().asked = Some(Instant::now());
    }

    pub fn expect(&self, batch: u32, needs_drive: bool) {
        self.inner.lock().unwrap().expected = Some((batch, Instant::now(), needs_drive));
    }

    pub fn holds(&self, batch: u32) -> bool {
        self.inner.lock().unwrap().batch(batch).is_some()
    }

    /// Deita fora o lote a meio.
    pub fn revoke(&self) {
        let mut inner = self.inner.lock().unwrap();
        (inner.allowed, inner.images, inner.asked, inner.expected) = (false, false, None, None);
        for batch in std::mem::take(&mut inner.batches).into_iter().flatten() {
            store::remove(batch.root);
        }
    }

    /// A recusa que o outro nó vê, ou onde guardar.
    pub fn open(self: &Arc<Self>, notice: &FileNotice) -> Result<Box<dyn Target>, String> {
        let Some(Clip { batch, entry, dropped, carried, image }) = notice.clip else { return Err(REFUSED.into()) };
        if image {
            return picture::open(self, notice.size);
        }
        let mut inner = self.inner.lock().unwrap();
        if !inner.allowed {
            return Err(batch::refused(dropped, "«Copiar e colar ficheiros» está desligado cá para esse nó"));
        }
        if entry == 0 {
            // Largar na borda é um gesto de quem controla este computador; um pedido nosso não o traz.
            let asked = !dropped && inner.asked.take().is_some_and(|at| at.elapsed() < ASKED);
            let drives = inner.drives;
            let wanted = |(id, at, drive): &mut (u32, Instant, bool)| *id == batch && at.elapsed() < EXPECTED * 3 && (drives || !*drive);
            let ours = carried && inner.expected.take_if(wanted).is_some();
            // O que ninguém pediu e quem não manda aqui envia tem um limite apertado.
            let pushed = !(drives || asked || ours);
            if pushed && (dropped || carried || !inner.shares) || notice.size == 0 || notice.size > MAX_LIST {
                return Err(batch::refused(dropped, "esse nó não manda neste computador, ou não foi pedido"));
            }
            let slot = if carried { 2 } else { usize::from(dropped) };
            if let Some(old) = inner.batches[slot].take() {
                store::remove(old.root);
            }
            let root = store::batch(&self.dir.lock().unwrap(), &self.node, dropped).map_err(|_| REFUSED)?;
            batch::accepted(dropped);
            inner.batches[slot] = Some(Batch { id: batch, dropped, carried, pushed, root, entries: vec![], missing: HashSet::new() });
            return Ok(targets::list(self.clone(), batch, notice.size));
        }
        let now = inner.batch(batch).filter(|now| now.missing.contains(&entry)).ok_or(REFUSED)?;
        let listed = &now.entries[entry as usize - 1];
        if listed.size != notice.size {
            return Err(REFUSED.into());
        }
        let (root, path) = (now.root.clone(), listed.path.clone());
        drop(inner);
        let part = store::create(&root, &path).map_err(|_| "o outro computador não conseguiu guardar o ficheiro")?;
        Ok(targets::file(self.clone(), batch, entry, part))
    }

    fn tell(&self, news: News) {
        let _ = self.events.send(Event::Clip { node: self.node.clone(), news });
    }

    #[cfg(test)]
    pub fn move_to(&self, dir: &Path) {
        *self.dir.lock().unwrap() = dir.into();
    }
}
