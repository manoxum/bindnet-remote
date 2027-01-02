//! Os monitores extra deste computador, um por nó.
use std::sync::Arc;

use anyhow::{Result, bail};

use super::Host;
use super::extension::Extension;
use super::mutter::End;
use crate::input::span::Wanted;

impl Host {
    /// O monitor extra de um nó: cria-se uma vez e fica até a sessão dele acabar.
    pub async fn extension(&self, node: &str, wanted: Wanted) -> Result<Arc<Extension>> {
        let mut monitors = self.monitors.lock().await;
        if let Some(how) = self.halted.lock().unwrap().get(node) {
            bail!("monitor extra: {}. Encerre o ecrã externo e volte a ligá-lo.", how.of_monitor());
        }
        let monitor = match monitors.get(node) {
            Some(monitor) => monitor.clone(),
            None => {
                let opened = Arc::new(Extension::open(&self.dir).await?);
                monitors.insert(node.to_string(), opened.clone());
                self.supervise_monitor(node.to_string(), &opened);
                opened
            }
        };
        monitor.place(wanted).await;
        Ok(monitor)
    }

    /// Fechado pelo sistema ou revogado, sai logo. Parado ou revogado não volta sozinho; depois
    /// do ecrã bloqueado, o pedido seguinte abre outro.
    fn supervise_monitor(&self, node: String, monitor: &Arc<Extension>) {
        let (ending, monitor) = (monitor.ending(), Arc::downgrade(monitor));
        let (monitors, halted) = (self.monitors.clone(), self.halted.clone());
        tokio::spawn(async move {
            let Some(how) = ending.await else { return };
            let Some(monitor) = monitor.upgrade() else { return };
            let mut all = monitors.lock().await;
            if all.get(&node).is_some_and(|used| Arc::ptr_eq(used, &monitor)) {
                all.remove(&node);
                if how != End::Locked {
                    halted.lock().unwrap().insert(node, how);
                }
            }
            drop(all);
            monitor.retire().await;
        });
    }

    /// Só o que já existe: mover um ladrilho nunca cria um monitor nem volta a perguntar ao sistema.
    pub async fn move_extension(&self, node: &str, wanted: Wanted) {
        let monitor = self.monitors.lock().await.get(node).cloned();
        if let Some(monitor) = monitor {
            monitor.place(wanted).await;
        }
    }

    /// Quem o via fechou-o. A paragem pedida ao sistema continua lembrada: reabrir não a desfaz.
    pub async fn drop_monitor(&self, node: &str) {
        self.monitors.lock().await.remove(node);
    }

    /// Retira os monitores dos nós que já não têm sessão de ecrã externo.
    pub async fn keep_monitors(&self, nodes: &[String]) {
        self.monitors.lock().await.retain(|node, _| nodes.contains(node));
        self.halted.lock().unwrap().retain(|node, _| nodes.contains(node));
    }
}
