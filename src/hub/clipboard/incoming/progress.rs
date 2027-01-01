//! O que vai chegando de um lote: a lista, cada ficheiro, e o fim dele.
use super::super::shared::MAX_PUSHED;
use super::{Inbound, Inner, News, REFUSED, Whole};
use crate::clipboard::files::{manifest, room, store};

impl Inbound {
    /// Chegou a lista inteira.
    pub(super) fn listed(&self, id: u32, data: &[u8]) -> std::io::Result<()> {
        let refused = |why: &'static str| {
            eprintln!("ficheiros recebidos recusados: {why}");
            std::io::Error::other(why)
        };
        let entries = manifest::read(data, cfg!(windows)).map_err(refused)?;
        let (total, dir) = (room::total(&entries), self.dir.lock().unwrap().clone());
        if total > room::limit(&self.links) {
            return Err(refused("passam do limite para o canal que há agora"));
        }
        if !room::fits(&dir, total) {
            return Err(refused("não há espaço no disco"));
        }
        let mut inner = self.inner.lock().unwrap();
        let batch = inner.slot(id).and_then(Option::as_mut).ok_or_else(|| std::io::Error::other(REFUSED))?;
        if batch.pushed && total > MAX_PUSHED {
            return Err(refused("sem se pedirem, são grandes demais"));
        }
        let files = entries.iter().enumerate().filter(|(_, entry)| !entry.dir && entry.size > 0);
        batch.missing = files.map(|(at, _)| at as u32 + 1).collect();
        batch.entries = entries;
        // Só um lote de copiar e colar mexe na área de transferência.
        if !batch.dropped {
            self.tell(News::Started(id));
        }
        self.settle(&mut inner, id);
        Ok(())
    }

    pub(super) fn arrived(&self, id: u32, entry: u32) -> std::io::Result<()> {
        let mut inner = self.inner.lock().unwrap();
        let batch = inner.slot(id).and_then(Option::as_mut).ok_or_else(|| std::io::Error::other(REFUSED))?;
        batch.missing.remove(&entry);
        self.settle(&mut inner, id);
        Ok(())
    }

    /// O lote ainda vale? Revogado ou substituído, não se grava mais nada dele.
    pub(super) fn wants(&self, id: u32) -> std::io::Result<()> {
        let inner = self.inner.lock().unwrap();
        inner.batch(id).map(|_| ()).ok_or_else(|| std::io::Error::other(REFUSED))
    }

    fn settle(&self, inner: &mut Inner, id: u32) {
        if let Some(batch) = inner.slot(id).and_then(|slot| slot.take_if(|batch| batch.missing.is_empty())) {
            let whole = Whole { batch: batch.id, dropped: batch.dropped, carried: batch.carried, root: batch.root, entries: batch.entries };
            self.tell(News::Arrived(whole));
        }
    }

    pub(super) fn abandon(&self, id: u32) {
        if let Some(batch) = self.inner.lock().unwrap().slot(id).and_then(Option::take) {
            store::remove(batch.root);
        }
    }
}
