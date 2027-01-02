//! O transporte em casa: o rato voltou à origem com o botão premido. Nada se enviou; o conteúdo
//! segue o ponteiro daqui até voltar a atravessar ou até se largar, e só aí se decide.
use std::path::{Path, PathBuf};

use tokio::time::Instant;

use super::Offer;
use super::window::Load;
use crate::appwindow::system;
use crate::dropzone::{self, Spot};
use crate::hub::Hub;
use crate::hub::edgedrop::frame::{CANCEL, message, window_message};
use crate::hub::edgedrop::note::note;
use crate::hub::edgedrop::out::Gesture;
use crate::input::keys;
use crate::preview::Preview;
use crate::wire::frames::{BUTTON, CARRY, read_code};

impl Hub {
    /// Atravessado → em casa: o outro lado tira a referência.
    pub(super) fn offer_home(&mut self) {
        let Some(offer) = self.carry.offer.as_ref() else { return };
        if let Some(peer) = self.peers.get_mut(&offer.node) {
            // Pelo caminho dos gestos, como a referência: uma nova ida não passa à frente deste aviso.
            peer.drive(CARRY, message(CANCEL, offer.batch, ""));
        }
        self.ghost_at_home();
    }

    /// A referência passa a seguir o ponteiro deste computador, onde a coisa está.
    pub(in crate::hub::edgedrop) fn ghost_at_home(&mut self) {
        let Some(offer) = self.carry.offer.as_mut() else { return };
        // Número novo: o que ainda vier da referência anterior não conta.
        offer.batch = getrandom::u32().unwrap_or_default();
        (offer.shown, offer.home, offer.since) = (false, true, Instant::now());
        let size = match offer.load {
            Load::Files(_) | Load::Beyond { .. } => None,
            Load::Window(_, size) => Some(size),
        };
        dropzone::returning();
        let spot = dropzone::ghost(offer.label.clone(), offer.carried, size);
        if let Some(preview) = offer.preview.as_deref().and_then(Preview::read) {
            dropzone::preview(preview);
        }
        let (node, batch) = (offer.node.clone(), offer.batch);
        note("o rato voltou com o botão premido: o que levava continua com ele");
        self.await_spot(&node, batch, spot);
    }

    /// Trazido pelo rato de outro nó, que empurra outra vez a borda: volta a ir com ele.
    pub(super) fn crossed_again(&mut self) -> bool {
        let Some(offer) = self.carry.offer.as_mut().filter(|offer| offer.home && !offer.carried) else { return false };
        let Load::Window(_, size) = offer.load else { return false };
        (offer.home, offer.shown, offer.since) = (false, true, Instant::now());
        dropzone::unghost();
        if let Some(peer) = self.peers.get_mut(&offer.node) {
            peer.links.send(CARRY, window_message(true, offer.batch, size, &offer.label));
        }
        self.send_preview();
        true
    }

    /// O rato de `node` empurrou a borda com o esqueleto que trouxe para aqui: volta com ele.
    pub(in crate::hub::edgedrop) fn window_goes_back(&mut self, node: &str) -> bool {
        self.carry.offer.as_ref().is_some_and(|offer| offer.node == node) && self.crossed_again()
    }

    /// Em casa não se segue nada pelos gestos captados, salvo o rato ir parar a outro lado.
    pub(super) fn follows_from_home(&mut self, gesture: Gesture) -> bool {
        let target = self.pilot.target();
        self.follow_to(target.as_deref());
        let Some(offer) = self.carry.offer.as_ref().filter(|offer| offer.home && offer.carried) else { return false };
        if target.as_ref().is_some_and(|node| *node != offer.node || gesture != Gesture::Other) {
            if gesture == Gesture::Released {
                dropzone::released();
            }
            self.give_up_offer("largado, ou levado a outro computador, antes de a referência lá estar");
        }
        true
    }

    /// O botão que o trouxe é o do nó: quando ele sobe, larga-se aqui.
    pub(in crate::hub::edgedrop) fn home_takes(&mut self, node: &str, kind: u8, data: &[u8]) -> bool {
        let ours = self.carry.offer.as_ref().is_some_and(|offer| offer.home && !offer.carried && offer.node == node);
        let up = |(code, down): (u16, bool)| !down && (code == keys::LEFT_BUTTON || code == keys::LEFT_BUTTON + 1);
        if ours && kind == BUTTON && read_code(data).is_some_and(up) {
            dropzone::land();
        }
        // O largar segue: é ele que solta o botão injetado.
        false
    }

    /// Largado em casa (ou desistido, sem sítio): um arrasto local, sem nada enviado.
    pub(in crate::hub::edgedrop) fn home_landed(&mut self, node: &str, batch: u32, spot: Option<Spot>) -> bool {
        let mine = |offer: &mut Offer| offer.home && offer.node == node && offer.batch == batch;
        let Some(offer) = self.carry.offer.take_if(mine) else { return false };
        dropzone::carrying(false);
        note("largado deste lado: a travessia acabou");
        // No Windows a referência não sabe de quem é o botão: quem o sabe é a travessia.
        match (spot.map(|spot| spot.taken_by(offer.carried)), offer.load) {
            (None, load) => {
                note("desistiu-se já em casa (Escape, ou a referência não se pôde mostrar)");
                self.leave_source(&load);
            }
            (Some(spot), Load::Beyond { from, batch }) => self.beyond_landed(&from, batch, spot),
            (Some(_), Load::Window(window, _)) => system::put(window),
            (Some(Spot::App(aim)), Load::Files(paths)) => self.deliver(Some((offer.node, aim, paths))),
            (Some(Spot::Folder(Some(folder))), Load::Files(paths)) => {
                tokio::task::spawn_blocking(move || copy_into(&paths, &folder));
            }
            (Some(Spot::Folder(None)), Load::Files(_)) => note("largado em casa sem pasta por baixo: fica tudo como estava"),
        }
        true
    }
}

/// Copia sem nunca mover nem substituir; na própria pasta de origem não faz nada.
fn copy_into(paths: &[PathBuf], folder: &Path) {
    let there = paths.iter().filter(|path| path.file_name().is_some_and(|name| folder.join(name).exists())).count();
    note(&format!("largado em casa numa pasta: {} por copiar, {there} já lá estavam", paths.len() - there));
    for path in paths {
        let Some(name) = path.file_name() else { continue };
        let to = folder.join(name);
        if to.exists() || folder.starts_with(path) {
            continue;
        }
        if copy(path, &to).is_err() {
            note("largado em casa: não se conseguiu copiar para essa pasta");
        }
    }
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let kind = std::fs::symlink_metadata(from)?;
    if kind.is_dir() {
        std::fs::create_dir(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if kind.is_file() {
        std::fs::copy(from, to)?;
    }
    Ok(())
}
