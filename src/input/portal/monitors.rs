//! Os monitores extra deste computador, um por nó.
use std::sync::Arc;

use anyhow::Result;

use super::Host;
use super::extension::Extension;
use crate::input::span::Wanted;

impl Host {
    /// O monitor extra de um nó: cria-se uma vez e fica até a sessão dele acabar.
    pub async fn extension(&self, node: &str, wanted: Wanted) -> Result<Arc<Extension>> {
        let mut monitors = self.monitors.lock().await;
        let monitor = match monitors.get(node) {
            Some(monitor) => monitor.clone(),
            None => {
                let opened = Arc::new(Extension::open(&self.dir).await?);
                monitors.insert(node.to_string(), opened.clone());
                opened
            }
        };
        monitor.place(wanted).await;
        Ok(monitor)
    }

    /// Só o que já existe: mover um ladrilho nunca cria um monitor nem volta a perguntar ao sistema.
    pub async fn move_extension(&self, node: &str, wanted: Wanted) {
        let monitor = self.monitors.lock().await.get(node).cloned();
        if let Some(monitor) = monitor {
            monitor.place(wanted).await;
        }
    }

    /// Retira os monitores dos nós que já não têm sessão de ecrã externo.
    pub async fn keep_monitors(&self, nodes: &[String]) {
        self.monitors.lock().await.retain(|node, _| nodes.contains(node));
    }
}
