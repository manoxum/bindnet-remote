//! Como se porta cada ligação: quanto guarda, quando desiste e quanto põe em trânsito.
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use quinn::congestion::ControllerFactory;
use quinn::{AckFrequencyConfig, ClientConfig, IdleTimeout, ServerConfig, TransportConfig, VarInt};

use crate::quic::keys::{DIRECT, Fingerprint, GESTURES, Own, PICTURES};
use crate::quic::rhythm::{Measured, Steady};

/// Imagens (ou ficheiros) a chegar ao mesmo tempo, e quanto se guarda de cada.
const STREAMS: u32 = 4;
const STREAM_WINDOW: u32 = 2 << 20;
/// Quanto se pode guardar uma confirmação: quanto mais cedo chega, mais cedo se repete o perdido.
const CONFIRM: Duration = Duration::from_millis(5);
/// Sem notícias este tempo, a ligação acabou.
const PATIENCE: Duration = Duration::from_secs(5);
/// Num canal que pode estar calado, os routers esquecem-se dele ao fim de 30 s.
const QUIET: Duration = Duration::from_secs(25);
const KEEP: Duration = Duration::from_secs(10);
/// Com o ecrã parado não passam imagens, e a ligação delas acabava e levava os gestos.
const STILL: Duration = Duration::from_secs(2);
/// Apertos de mão à espera; quem lá chega já passou pela porta.
const WAITING: usize = 4;

fn transport(rtt: Duration, name: &[u8]) -> Arc<TransportConfig> {
    let (mut config, mut confirming, direct) = (TransportConfig::default(), AckFrequencyConfig::default(), name == DIRECT);
    confirming.max_ack_delay(Some(CONFIRM));
    let rhythm: Arc<dyn ControllerFactory + Send + Sync> = if name == GESTURES { Arc::new(Steady) } else { Arc::new(Measured) };
    let keep = match name {
        DIRECT => Some(KEEP),
        PICTURES => Some(STILL),
        // As medidas do canal não o deixam calado.
        _ => None,
    };
    let patience = if direct { QUIET } else { PATIENCE };
    config
        .initial_rtt(rtt.clamp(Duration::from_millis(10), Duration::from_millis(333)))
        .max_idle_timeout(Some(IdleTimeout::from(VarInt::from_u32(patience.as_millis() as u32))))
        .keep_alive_interval(keep)
        .ack_frequency_config(Some(confirming))
        .congestion_controller_factory(rhythm)
        .max_concurrent_bidi_streams(u32::from(direct).into())
        .max_concurrent_uni_streams(if direct { 0 } else { STREAMS }.into())
        .stream_receive_window(STREAM_WINDOW.into())
        .receive_window((2 * STREAM_WINDOW).into())
        .datagram_receive_buffer_size((!direct).then_some(64 << 10))
        // Um pacote por sair já está ultrapassado pelo seguinte, que leva o mesmo e mais.
        .datagram_send_buffer_size(4 << 10);
    Arc::new(config)
}

pub fn server(own: &Own, theirs: Fingerprint, name: &[u8], rtt: Duration) -> Result<ServerConfig> {
    let mut config = ServerConfig::with_crypto(Arc::new(own.server(theirs, name)?));
    config.migration(false).max_incoming(WAITING).transport_config(transport(rtt, name));
    Ok(config)
}

pub fn client(own: &Own, theirs: Fingerprint, name: &[u8], rtt: Duration) -> Result<ClientConfig> {
    let mut config = ClientConfig::new(Arc::new(own.client(theirs, name)?));
    config.transport_config(transport(rtt, name));
    Ok(config)
}
