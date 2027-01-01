//! Quantas imagens o descodificador retém e quanto demora cada uma: `cargo test decoder_holds_nothing -- --ignored --nocapture`.
use std::time::Instant;

use super::source::encoded;
use crate::screen::win::device::{self, Runtime};
use crate::screen::win::show::image::decode::Decoder;

#[test]
#[ignore = "pede uma placa gráfica"]
fn decoder_holds_nothing() {
    let _runtime = Runtime::start().unwrap();
    let (card, _context) = device::create().unwrap();
    let mut decoder = Decoder::open(&card).unwrap();
    let (mut held, mut took) = (0, Vec::new());
    for unit in encoded(60) {
        let micros = u64::from_be_bytes(unit[1..9].try_into().unwrap());
        let began = Instant::now();
        let frame = decoder.decode(&unit[9..], micros).unwrap();
        took.push(began.elapsed().as_secs_f64() * 1000.0);
        held += u32::from(frame.is_none_or(|frame| frame.micros != micros));
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    took.sort_by(f64::total_cmp);
    println!("retidas {held} de {}; cada uma: metade até {:.1} ms, pior {:.1} ms", took.len(), took[took.len() / 2], took[took.len() - 1]);
    assert_eq!(held, 0);
}
