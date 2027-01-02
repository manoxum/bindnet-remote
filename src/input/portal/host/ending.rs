//! A sessão que acaba sem ninguém daqui pedir: sai logo, para nada captar um nó que já morreu.
use std::sync::Arc;
use std::time::Duration;

use tokio::time::sleep;

use super::super::mutter::{self, End, route};
use super::{Backend, Host};

/// De quanto em quanto tempo se vê se o ecrã já foi desbloqueado.
const LOCKED: Duration = Duration::from_secs(3);

impl Host {
    pub(super) fn supervise(&self, desktop: &Arc<Backend>) {
        let Some(ending) = desktop.ending() else { return };
        let (now, ended, desktop) = (self.now.clone(), self.ended.clone(), Arc::downgrade(desktop));
        tokio::spawn(async move {
            let Some(how) = ending.await else { return };
            let Some(desktop) = desktop.upgrade() else { return };
            // Só se ainda é esta a sessão em uso.
            let used = now.send_if_modified(|now| now.as_ref().is_some_and(|(_, used)| Arc::ptr_eq(used, &desktop)) && now.take().is_some());
            if used {
                ended.send_replace(Some(how));
                desktop.close().await;
            }
        });
    }

    /// Espera que a sessão acabe ou não abra por causa do sistema; devolve a razão, para a pessoa.
    pub async fn lost(&self) -> String {
        let mut ended = self.ended.subscribe();
        let how = ended.wait_for(Option::is_some).await.ok().and_then(|how| *how);
        match how {
            Some(how) => how.to_string(),
            None => std::future::pending().await,
        }
    }

    /// Volta quando se pode reabrir, depois de desbloquear. Parada ou revogada, só com novo pedido:
    /// `false` diz que a autorização saiu com o ecrã bloqueado, e a razão passou a ser essa.
    pub async fn reopenable(&self) -> bool {
        if *self.ended.borrow() == Some(End::Locked) {
            loop {
                sleep(LOCKED).await;
                if !route::direct() {
                    self.ended.send_replace(Some(End::Revoked));
                    return false;
                }
                if !mutter::locked().await {
                    return true;
                }
            }
        }
        std::future::pending().await
    }
}
