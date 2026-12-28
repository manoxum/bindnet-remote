//! Onde os blocos se gravam: a lista em memória, cada ficheiro no seu lugar.
use std::sync::Arc;

use super::Inbound;
use crate::bulk::Target;
use crate::clipboard::files::store::Part;

struct List {
    inbound: Arc<Inbound>,
    batch: u32,
    data: Vec<u8>,
}

/// `size` já foi limitado a `MAX_LIST`.
pub fn list(inbound: Arc<Inbound>, batch: u32, size: u64) -> Box<dyn Target> {
    Box::new(List { inbound, batch, data: vec![0; size as usize] })
}

impl Target for List {
    fn write_at(&mut self, data: &[u8], offset: u64) -> std::io::Result<()> {
        let place = self.data.get_mut(offset as usize..).and_then(|rest| rest.get_mut(..data.len()));
        place.ok_or_else(|| std::io::Error::other("fora da lista"))?.copy_from_slice(data);
        Ok(())
    }

    fn finish(self: Box<Self>) -> std::io::Result<()> {
        self.inbound.listed(self.batch, &self.data)
    }
}

struct Entry {
    inbound: Arc<Inbound>,
    batch: u32,
    entry: u32,
    part: Part,
    done: bool,
}

pub fn file(inbound: Arc<Inbound>, batch: u32, entry: u32, part: Part) -> Box<dyn Target> {
    Box::new(Entry { inbound, batch, entry, part, done: false })
}

impl Target for Entry {
    fn write_at(&mut self, data: &[u8], offset: u64) -> std::io::Result<()> {
        self.inbound.wants(self.batch)?;
        self.part.write_at(data, offset)
    }

    fn finish(mut self: Box<Self>) -> std::io::Result<()> {
        self.done = true;
        self.inbound.arrived(self.batch, self.entry)
    }
}

/// Largado a meio (quem envia cancelou): o lote já não se completa.
impl Drop for Entry {
    fn drop(&mut self) {
        if !self.done {
            self.inbound.abandon(self.batch);
        }
    }
}
