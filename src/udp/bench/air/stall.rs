//! O telefone pelo meio: o rádio pára de vez em quando e tudo espera. Medido no caminho Windows,
//! USB, telefone e Wi-Fi: mediana de 2 ms, p95 até 115 ms e máximos de 350 ms.
use std::time::Duration;

use super::Net;

/// As redes dessas paragens.
pub fn phones() -> [(&'static str, Net); 3] {
    let net = |mbps: f64, stall_ms, loss, burst| Net { kbps: mbps * 1000.0, one_way_ms: 1.0, loss, burst, jitter_ms: 1.0, stall_ms };
    [
        ("telefone: paragens até 130 ms, 60 Mbit/s", net(60.0, 130.0, 0.0, 1.0)),
        ("telefone: paragens até 350 ms, 60 Mbit/s", net(60.0, 350.0, 0.0, 1.0)),
        ("telefone: paragens até 350 ms, 25 Mbit/s", net(25.0, 350.0, 0.5, 2.0)),
    ]
}

/// Quando o rádio volta, se em `at` (desde o começo) estava parado. Igual em todas as corridas.
pub(super) fn awake(at: Duration, longest_ms: f64, series: u64) -> Duration {
    let slot = at.as_millis() as u64 / 1000;
    let mix = series.wrapping_mul(0x94D0_49BB_1331_11EB);
    let roll = |salt: u64| {
        (slot.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(salt).wrapping_add(mix).wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 11) as f64 / (1u64 << 53) as f64
    };
    let from = slot * 1000 + (roll(1) * (1000.0 - longest_ms)) as u64;
    // Muitas curtas e algumas longas.
    let lasts = longest_ms * (0.12 + 0.88 * roll(2) * roll(2));
    let (from, to) = (Duration::from_millis(from), Duration::from_millis(from + lasts as u64));
    if longest_ms > 0.0 && at >= from && at < to { to } else { at }
}
