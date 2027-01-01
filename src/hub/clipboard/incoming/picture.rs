//! A imagem copiada no outro computador, junta em memória e só entregue inteira.
use std::sync::Arc;

use super::{ASKED, Inbound, News, REFUSED};
use crate::bulk::Target;
use crate::clipboard::image::{self, MAX_IMAGE};
use crate::hub::clipboard::image::Picture;

struct Arriving {
    inbound: Arc<Inbound>,
    data: Vec<u8>,
}

/// Vale a permissão do texto: de quem manda aqui, de quem se está a ver, de quem partilha todas as cópias, ou porque se pediu há pouco.
pub fn open(inbound: &Arc<Inbound>, size: u64) -> Result<Box<dyn Target>, String> {
    let mut inner = inbound.inner.lock().unwrap();
    let asked = inner.asked.take().is_some_and(|at| at.elapsed() < ASKED);
    if !inner.images || !(inner.drives || inner.viewing || inner.shares || asked) || size == 0 || size > MAX_IMAGE as u64 {
        return Err(REFUSED.into());
    }
    Ok(Box::new(Arriving { inbound: inbound.clone(), data: vec![0; size as usize] }))
}

impl Target for Arriving {
    fn write_at(&mut self, data: &[u8], offset: u64) -> std::io::Result<()> {
        // Desligado a meio, já não se quer.
        if !self.inbound.inner.lock().unwrap().images {
            return Err(std::io::Error::other("a partilha foi desligada"));
        }
        let place = self.data.get_mut(offset as usize..).and_then(|rest| rest.get_mut(..data.len()));
        place.ok_or_else(|| std::io::Error::other("fora da imagem"))?.copy_from_slice(data);
        Ok(())
    }

    fn finish(self: Box<Self>) -> std::io::Result<()> {
        if !image::valid(&self.data) {
            return Err(std::io::Error::other("não é uma imagem PNG aceitável"));
        }
        self.inbound.tell(News::Picture(Picture::Arrived(self.data)));
        Ok(())
    }
}
