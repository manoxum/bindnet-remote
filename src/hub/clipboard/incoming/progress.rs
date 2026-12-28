//! O que vai chegando de um lote: a lista, cada ficheiro, e o fim dele.
use super::{Inbound, Inner, News, REFUSED, Whole};
use crate::clipboard::files::{manifest, room, store};

impl Inbound {
    /// Chegou a lista inteira.
    pub(super) fn listed(&self, id: u32, data: &[u8]) -> std::io::Result<()> {
        let entries = manifest::read(data, cfg!(windows)).map_err(std::io::Error::other)?;
        let (total, dir) = (room::total(&entries), self.dir.lock().unwrap().clone());
        if total > room::limit(&self.links) || !room::fits(&dir, total) {
            return Err(std::io::Error::other("os ficheiros não cabem"));
        }
        let mut inner = self.inner.lock().unwrap();
        let batch = inner.batch.as_mut().filter(|now| now.id == id).ok_or_else(|| std::io::Error::other(REFUSED))?;
        let files = entries.iter().enumerate().filter(|(_, entry)| !entry.dir && entry.size > 0);
        batch.missing = files.map(|(at, _)| at as u32 + 1).collect();
        batch.entries = entries;
        self.tell(News::Started(id));
        self.settle(&mut inner);
        Ok(())
    }

    pub(super) fn arrived(&self, id: u32, entry: u32) -> std::io::Result<()> {
        let mut inner = self.inner.lock().unwrap();
        let batch = inner.batch.as_mut().filter(|now| now.id == id).ok_or_else(|| std::io::Error::other(REFUSED))?;
        batch.missing.remove(&entry);
        self.settle(&mut inner);
        Ok(())
    }

    /// O lote ainda vale? Revogado ou substituído, não se grava mais nada dele.
    pub(super) fn wants(&self, id: u32) -> std::io::Result<()> {
        let inner = self.inner.lock().unwrap();
        inner.batch.as_ref().filter(|now| now.id == id).map(|_| ()).ok_or_else(|| std::io::Error::other(REFUSED))
    }

    fn settle(&self, inner: &mut Inner) {
        if let Some(batch) = inner.batch.take_if(|batch| batch.missing.is_empty()) {
            self.tell(News::Arrived(Whole { batch: batch.id, root: batch.root, entries: batch.entries }));
        }
    }

    pub(super) fn abandon(&self, id: u32) {
        if let Some(batch) = self.inner.lock().unwrap().batch.take_if(|batch| batch.id == id) {
            store::remove(batch.root);
        }
    }
}
