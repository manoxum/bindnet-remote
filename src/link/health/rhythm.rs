//! De quanto em quanto se mede, e quanto se espera.
use std::time::Duration;

/// De quanto em quanto se mede um canal parado, e quando se dá por caído.
pub struct Rhythm {
    pub(super) rest: Duration,
    pub(super) dead: Duration,
}

pub const CONTROL: Rhythm = Rhythm { rest: Duration::from_secs(1), dead: Duration::from_secs(5) };
pub const SERVICES: Rhythm = Rhythm { rest: Duration::from_secs(10), dead: Duration::from_secs(25) };
/// Serviços entre computadores: há o gateway para onde passar, e um pedido à espera de resposta
/// não envia nada que mostre a queda.
pub const COMPUTERS: Rhythm = Rhythm { rest: Duration::from_secs(2), dead: Duration::from_secs(10) };
/// Bluetooth de reserva enquanto há um meio mais rápido. Partilha a antena com o Wi-Fi: cada medida
/// tirava-o do repouso e calava o hotspot umas dezenas de milissegundos.
pub(super) const PARKED: Rhythm = Rhythm { rest: Duration::from_secs(20), dead: Duration::from_secs(65) };
/// As primeiras medidas vêm depressa, para se poder escolher.
pub(super) const YOUNG: usize = 8;
/// Em uso, uma queda nota-se depressa.
pub(super) const PING_BUSY: Duration = Duration::from_millis(200);
pub(super) const BUSY: Duration = Duration::from_secs(3);
/// Um ping sem resposta há este tempo: o canal perde a vez para um que responda; só se
/// fecha muito depois, para um soluço não obrigar a ligar de novo.
pub const STALE_AFTER: Duration = Duration::from_millis(500);
/// Ainda não se troca de canal, mas também não se culpa a qualidade da imagem.
pub const SILENT_AFTER: Duration = Duration::from_millis(150);
/// Até à primeira medição, um canal não é preferido.
pub const UNKNOWN: Duration = Duration::from_secs(1);
