//! Ligações a serviços (HTTPS: serviços, ficheiros, VPN) levadas por todos os canais até outro
//! nó. Cada byte tem lugar e fica guardado até ser confirmado: se um canal cai, o que faltava
//! segue por outro e a ligação continua, sem quem a usa dar por isso. Ver docs/SoT/remote-control.md.
use std::time::Duration;

pub mod entrance;
mod flows;
mod hello;
mod incoming;
mod open;
mod outgoing;
mod pump;
mod relay;
mod segment;
mod state;
#[cfg(test)]
mod tests;

pub use flows::Tunnel;
pub use relay::Target;

/// Quanto pode ir a caminho, por ligação, sem quem recebe ter lido.
const WINDOW: u64 = 2 << 20;
/// Quanto se aceita da aplicação à frente do que já foi confirmado.
const BUFFER: u64 = 2 << 20;
/// Memória de todas as ligações, de todos os nós, em cada sentido: acima disto cada uma fica com
/// pouco. Chega para 200 Mbit/s a 160 ms de distância (200 Mbit/s x 0,16 s = 4 MB), e o processo é
/// o mesmo do controle.
const TOTAL: u64 = 4 << 20;
/// O que uma ligação pode sempre ter por confirmar, para nenhuma parar por causa das outras.
const FLOOR: u64 = 16 << 10;
/// O mais que se anuncia acima do total.
const NARROW: u64 = 64 << 10;
/// O que se pode enviar antes da primeira resposta, que já diz a janela de quem recebe.
const FIRST: u64 = 256 << 10;
/// Uma ligação que não recebe nada há este tempo não conta ao repartir a memória.
const BUSY: Duration = Duration::from_secs(2);
/// Quem envia pode já ter janelas grandes prometidas. Acima disto acaba a ligação que mais guarda.
const CEILING: u64 = 8 << 20;
/// Ligações abertas ao mesmo tempo por nó.
const MAX_FLOWS: usize = 256;
