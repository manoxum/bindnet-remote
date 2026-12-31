//! «Encerrar todas as ligações»: larga as sessões ativas, avisando cada par antes de fechar;
//! não muda nenhum acordo nem para o agente — uma sessão larga reconecta-se sozinha a seguir,
//! como depois de uma queda de rede normal.
use super::Hub;
use crate::wire::frames::VIEW_INFO;
use crate::wire::messages::{ViewInfo, encode};

const CLOSED: &str = "Sessão encerrada neste computador.";

impl Hub {
    pub(in crate::hub) fn end_all_sessions(&mut self) {
        let ids: Vec<String> = self.peers.keys().cloned().collect();
        for id in &ids {
            // Enquanto o canal ainda está aberto, para a mensagem chegar mesmo.
            if let Some(peer) = self.peers.get_mut(id)
                && let Some((_, window)) = peer.window.take()
            {
                window.send(VIEW_INFO, &encode(&ViewInfo { error: CLOSED.into(), close: true, ..ViewInfo::default() }));
            }
            // Larga qualquer monitor projetado (limpa `self.projected` e o restore); a janela já
            // foi fechada acima, por isso não manda a mesma mensagem outra vez.
            self.unproject_lost(id);
            // Mesmo caso de `configure` quando um acordo sai da lista: acabou, sem esperar nada.
            self.lose(id);
        }
        self.tell(true);
    }
}
