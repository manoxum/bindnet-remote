//! Porque é que uma travessia de ficheiros não aconteceu: uma linha por acontecimento no registo do
//! agente, só com textos fixos, nunca nomes, caminhos nem conteúdo. Nada disto corre nos ganchos.
use crate::appwindow::log::note_as;
use crate::hub::Hub;

pub(super) fn note(why: &str) {
    note_as("atravessar ficheiros", why);
}

impl Hub {
    /// O que impede uma referência do nó de cair aqui. `local`: é o rato daqui que a leva, e então
    /// não se mexe neste computador por fora: não precisa da permissão do sistema nem de lugar.
    pub(super) fn land_refusal(&self, node: &str, local: bool) -> Option<&'static str> {
        let Some(peer) = self.peers.get(node) else { return Some("o nó já não está ligado") };
        match () {
            _ if !peer.node.clipboard_files => Some("«Copiar e colar ficheiros» está desligado cá para esse nó"),
            _ if peer.node.mobile => Some("um celular não atravessa ficheiros"),
            _ if local => None,
            _ if !self.ready => Some("o sistema ainda não deu a permissão para mexer neste computador"),
            _ if !self.admits(node) => Some("já cá está o máximo de pessoas"),
            _ if self.room.crowded() => Some("há mais de uma pessoa a controlar"),
            _ => None,
        }
    }
}
