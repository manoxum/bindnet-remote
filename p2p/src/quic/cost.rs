//! Quanto custa a proteção de cada moldura, sem rede nenhuma:
//! `cargo test --release -p bindnet-p2p quic::cost -- --ignored --nocapture`.
//! Linhas `CUSTO|<proteção>|<bytes>|<ns de mediana>|<ns de p95>`; a bateria reprova o que passar do teto.
use std::hint::black_box;
use std::time::Instant;

use ring::aead::{AES_128_GCM, AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};

const TURNS: usize = 20_000;

fn report(name: &str, size: usize, mut turn: impl FnMut()) {
    let mut took: Vec<u128> = (0..TURNS)
        .map(|_| {
            let start = Instant::now();
            turn();
            start.elapsed().as_nanos()
        })
        .collect();
    took.sort_unstable();
    println!("CUSTO|{name}|{size}|{}|{}", took[TURNS / 2], took[TURNS * 95 / 100]);
}

/// Cifrar de um lado e decifrar do outro, como faz o QUIC a cada pacote. 60 bytes é um gesto; 1400,
/// um pedaço de imagem.
#[test]
#[ignore = "mede tempo: só na bateria"]
fn protecting_a_packet() {
    for (name, algorithm) in [("p2p-aes128", &AES_128_GCM), ("p2p-aes256", &AES_256_GCM)] {
        let key = LessSafeKey::new(UnboundKey::new(algorithm, &[7; 32][..algorithm.key_len()]).unwrap());
        for size in [60, 1400] {
            let (mut packet, mut count) = (vec![0u8; size], 0u64);
            report(name, size, || {
                count += 1;
                let mut number = [0; 12];
                number[4..].copy_from_slice(&count.to_be_bytes());
                packet.truncate(size);
                key.seal_in_place_append_tag(Nonce::assume_unique_for_key(number), Aad::from([1u8; 13]), &mut packet).unwrap();
                black_box(key.open_in_place(Nonce::assume_unique_for_key(number), Aad::from([1u8; 13]), &mut packet).unwrap());
            });
        }
    }
}
