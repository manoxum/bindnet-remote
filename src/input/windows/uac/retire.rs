//! Pedir ao serviço `BindnetUac` que retire o que se autorizou: tudo, ou só uma parte.
use std::time::Duration;

use bindnet_uac::{PublicKey, RETIRE_PIPE, Taken};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{pipe, registry};

const PATIENCE: Duration = Duration::from_secs(2);

/// Se ainda está em alguma lista. `None`: não se sabe.
pub fn listed(key: &PublicKey) -> Option<bool> {
    let lists: Option<Vec<_>> = ["View", "Unlock", "Far"].into_iter().map(registry::listed).collect();
    lists.map(|lists| lists.iter().any(|all| all.contains(key)))
}

/// O que ele responde não conta: quem pede volta a ver a lista. Sem serviço, tenta-se mais tarde.
pub async fn retire(key: PublicKey, what: Taken) {
    let Some(mut pipe) = pipe::open(RETIRE_PIPE) else { return };
    let _ = tokio::time::timeout(PATIENCE, async {
        pipe.write_all(&bindnet_uac::retire(&key, what)).await?;
        pipe.read_u8().await
    })
    .await;
}
