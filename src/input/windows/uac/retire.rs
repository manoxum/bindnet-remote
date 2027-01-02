//! Pedir ao serviço `BindnetUac` que retire a autorização de ver de um acordo que acabou.
use std::time::Duration;

use bindnet_uac::{PublicKey, RETIRE_PIPE};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{pipe, registry};

const PATIENCE: Duration = Duration::from_secs(2);

/// `None`: não se sabe.
pub fn listed(key: &PublicKey) -> Option<bool> {
    registry::listed("View").map(|all| all.contains(key))
}

/// O que ele responde não conta: quem pede volta a ver a lista. Sem serviço, tenta-se mais tarde.
pub async fn retire(key: PublicKey) {
    let Some(mut pipe) = pipe::open(RETIRE_PIPE) else { return };
    let _ = tokio::time::timeout(PATIENCE, async {
        pipe.write_all(&bindnet_uac::retire(&key)).await?;
        pipe.read_u8().await
    })
    .await;
}
