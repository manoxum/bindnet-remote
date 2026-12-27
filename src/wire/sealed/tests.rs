use std::time::Duration;

use tokio::io::duplex;
use tokio::time::{Instant, advance};

use super::lock::LIMITS;
use super::*;

fn pair(renews: bool) -> (Reader, Writer) {
    let (near, far) = duplex(1 << 20);
    let (_, writer) = open(Box::new(near), [1; 32], [2; 32], renews, None);
    let (reader, _) = open(Box::new(far), [2; 32], [1; 32], renews, None);
    (reader, writer)
}

async fn passes(reader: &mut Reader, writer: &mut Writer, count: usize) {
    for turn in 0..count {
        writer.write(5, &[turn as u8; 40]).await.unwrap();
        assert_eq!(reader.read().await.unwrap(), (5, vec![turn as u8; 40]));
    }
}

#[tokio::test(start_paused = true)]
async fn keys_are_renewed_without_stopping() {
    let (mut reader, mut writer) = pair(true);
    (writer.lock.limits.frames, reader.lock.limits.frames) = (10, 10);
    passes(&mut reader, &mut writer, 100).await;
    writer.lock.limits.bytes = 200;
    passes(&mut reader, &mut writer, 100).await;
    // E com o tempo, mesmo sem ter passado quase nada.
    (writer.lock.limits, reader.lock.limits) = (LIMITS, LIMITS);
    writer.write(5, &[]).await.unwrap();
    reader.read().await.unwrap();
    let before = writer.lock.limits.age;
    passes(&mut reader, &mut writer, 40).await;
    advance(before + Duration::from_secs(1)).await;
    passes(&mut reader, &mut writer, 200).await;
}

/// Sem saber renovar, o canal acaba antes de repetir um contador, e volta-se a ligar.
#[tokio::test]
async fn the_old_version_ends_at_the_limit() {
    let (mut reader, mut writer) = pair(false);
    writer.lock.limits.frames = 10;
    passes(&mut reader, &mut writer, 10).await;
    assert!(writer.write(5, &[]).await.is_err());
    // Quem recebe também não aceita mais do que o máximo.
    let (mut reader, mut writer) = pair(true);
    reader.lock.limits.frames = 10;
    passes(&mut reader, &mut writer, 11).await;
    writer.write(5, &[]).await.unwrap();
    assert!(reader.read().await.is_err());
}

#[tokio::test]
async fn a_renewal_carries_nothing_else() {
    let (mut reader, mut writer) = pair(true);
    writer.write(RENEW, b"x").await.unwrap();
    assert!(reader.read().await.is_err());
    // Para um nó da versão 1 é só um tipo desconhecido.
    let (mut reader, mut writer) = pair(false);
    writer.write(RENEW, b"x").await.unwrap();
    assert_eq!(reader.read().await.unwrap(), (RENEW, b"x".to_vec()));
}

/// Quanto custa uma moldura de gesto com e sem renovação:
/// cargo test --release renewal_costs_nothing -- --ignored --nocapture
#[tokio::test]
#[ignore = "mede tempo"]
async fn renewal_costs_nothing_per_frame() {
    const FRAMES: u32 = 200_000;
    let mut times = [vec![], vec![]];
    for _ in 0..7 {
        for renews in [false, true] {
            let (mut reader, mut writer) = pair(renews);
            let started = Instant::now();
            for _ in 0..FRAMES {
                writer.write(12, &[1; 8]).await.unwrap();
                reader.read().await.unwrap();
            }
            times[renews as usize].push(started.elapsed() / FRAMES);
        }
    }
    let [old, new] = times.map(|mut times| {
        times.sort();
        times[3]
    });
    println!("cifrar, passar e decifrar uma moldura: versão 1 {old:?}, versão 2 {new:?}");
    assert!(new < old + Duration::from_nanos(100), "{old:?} {new:?}");
}
