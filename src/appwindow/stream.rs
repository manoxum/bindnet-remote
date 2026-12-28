//! A imagem de uma só janela, pelo mesmo compasso e a mesma codificação do ecrã. Não entra na
//! captura partilhada: é só de quem a recebeu.
use std::sync::Arc;

use crate::input::Source;
use crate::link::{Session, Set};
use crate::screen::{share_source, show};
use crate::wire::messages::ViewRequest;

/// `element`: a linha do GStreamer que apanha a janela, com o tamanho dela em píxeis.
pub async fn stream(element: String, width: u32, height: u32, request: ViewRequest, links: Arc<Set>) {
    show(&links, Session::of_view(&request), |rate, output, pace| {
        let source = Source { element: element.clone(), width: width.into(), height: height.into(), keep: None };
        async move { share_source(source, request, rate, output, pace).await }
    })
    .await;
}
