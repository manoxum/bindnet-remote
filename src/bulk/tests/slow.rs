//! Quanto um disco lento atrasa as teclas, com e sem o fio próprio.
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{Instant, sleep};

use super::super::{Receiver, Target};
use super::{MB, Side, payload, road, start};
use crate::wire::frames::{self, KEY};

/// Antes e depois do fio do disco, com um disco que demora 20 ms por bloco:
/// `cargo test slow_disk -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "mede tempo: imprime o atraso das teclas"]
async fn slow_disk_and_keys() {
    for (name, inline) in [("no fio do controle", true), ("no fio do disco", false)] {
        let ((a, _), (mut b, mut pressed)) = (Side::new(true, None), Side::new(false, None));
        let open: super::super::receiver::Open = Box::new(|_| Ok(Box::new(Slow) as Box<dyn Target>));
        b.receiver = Arc::new(if inline { Receiver::inline(b.set.clone(), open) } else { Receiver::new(b.set.clone(), open) });
        let _road = road("wifi", 30.0 * MB, 2, &a, &b).await;
        sleep(Duration::from_millis(1200)).await;
        let alone = typing_outside(&a, &mut pressed, 500).await;
        let sent = start(&a, &payload(64 << 20));
        sleep(Duration::from_millis(300)).await;
        let during = typing_outside(&a, &mut pressed, 3000).await;
        println!("gravar {name}: tecla p95 {alone:?} sozinha, {during:?} com ficheiro");
        sent.abort();
    }
}

/// Como um rato: as teclas partem de outro fio, mesmo com o do controle preso a gravar.
async fn typing_outside(a: &Side, pressed: &mut mpsc::UnboundedReceiver<Instant>, during: u64) -> Duration {
    let set = a.set.clone();
    let keys = std::thread::spawn(move || {
        let mut sent = vec![];
        for count in 0..during / 5 {
            sent.push(Instant::now());
            set.send(KEY, frames::code(30, count % 2 == 0));
            std::thread::sleep(Duration::from_millis(5));
        }
        sent
    });
    let mut arrived = vec![];
    for _ in 0..during / 5 {
        arrived.push(pressed.recv().await.unwrap());
    }
    let mut delays: Vec<Duration> = keys.join().unwrap().iter().zip(arrived).map(|(sent, at)| at - *sent).collect();
    delays.sort();
    delays[delays.len() * 95 / 100]
}

struct Slow;

impl Target for Slow {
    fn write_at(&mut self, _: &[u8], _: u64) -> std::io::Result<()> {
        std::thread::sleep(Duration::from_millis(20));
        Ok(())
    }
    fn finish(self: Box<Self>) -> std::io::Result<()> {
        Ok(())
    }
}
