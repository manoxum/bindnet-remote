//! Quanto custa cifrar e decifrar uma moldura da sessão por TCP, sem rede nenhuma:
//! `cargo test --release udp::bench::turns::cost -- --ignored --nocapture`.
//! A mesma linha `CUSTO|…` do canal direto (p2p/src/quic/cost.rs).
use std::hint::black_box;
use std::time::Instant;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{AeadInOut, KeyInit};

const TURNS: usize = 20_000;

#[test]
#[ignore = "mede tempo: só na bateria"]
fn protecting_a_frame() {
    let cipher = Aes256Gcm::new(&[7u8; 32].into());
    for size in [60, 1400, 40_000] {
        let (mut frame, mut took) = (vec![0u8; size], Vec::with_capacity(TURNS));
        for count in 0..TURNS as u64 {
            let mut nonce = [0u8; 12];
            nonce[4..].copy_from_slice(&count.to_be_bytes());
            let start = Instant::now();
            let tag = cipher.encrypt_inout_detached(&nonce.into(), b"", frame.as_mut_slice().into()).unwrap();
            cipher.decrypt_inout_detached(&nonce.into(), b"", frame.as_mut_slice().into(), &tag).unwrap();
            took.push(start.elapsed().as_nanos());
            black_box(&frame);
        }
        took.sort_unstable();
        println!("CUSTO|sessao-aes256|{size}|{}|{}", took[TURNS / 2], took[TURNS * 95 / 100]);
    }
}
