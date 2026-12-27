//! Um serviço de outro computador a descarregar sem parar, na mesma rede do ecrã, do som e do rato.
//! `BENCH_SERVICES`: `direta` (túnel do agente) ou `gateway` (uma ligação TCP só dela, como o nginx
//! faz), `sobe` para ir no sentido do rato em vez do da imagem, e `pasta` para copiar uma pasta, com
//! o ritmo do programa de computador, em vez de descarregar sem parar.
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::air::Air;
use super::folder::{BLOCK, Copy};
use super::road::{AbortOnDrop, stream};
use crate::link::{Link, Medium, Set};
use crate::tunnel::Tunnel;
use crate::wire::conn::{self, DIRECT, Secret};

/// `BENCH_QUIET`: só som, sem imagem nem gestos.
pub fn quiet() -> bool {
    std::env::var("BENCH_QUIET").is_ok()
}

/// Guarda o que corre e conta o que chegou.
pub struct Load {
    _tasks: Vec<AbortOnDrop>,
    pub bytes: Arc<AtomicUsize>,
}

fn keep(work: impl Future<Output = ()> + Send + 'static) -> AbortOnDrop {
    AbortOnDrop(tokio::spawn(work).abort_handle())
}

/// `from` é quem envia; `there` o sentido por onde vai.
pub async fn start(there: &Arc<Air>, back: &Arc<Air>, from: &Arc<Set>, to: &Arc<Set>) -> Option<Load> {
    let kind = std::env::var("BENCH_SERVICES").ok().filter(|kind| !kind.is_empty())?;
    let bytes = Arc::new(AtomicUsize::new(0));
    let (up, tunnel) = (kind.contains("sobe"), kind.contains("direta"));
    let ((there, back), (from, to)) = if up { ((back, there), (to, from)) } else { ((there, back), (from, to)) };
    let (mut near, mut far) = stream(there, back, tunnel).await;
    let count = bytes.clone();
    let mut copy = kind.contains("pasta").then(|| Copy::new(from.clone()));
    if !tunnel {
        let send = keep(async move {
            let block = vec![7; BLOCK];
            while near.write_all(&block).await.is_ok() {
                if let Some(copy) = &mut copy {
                    copy.turn().await;
                }
            }
        });
        let hear = keep(async move {
            let mut data = vec![0; 64 << 10];
            while let Ok(size) = far.read(&mut data).await {
                count.fetch_add(size, Ordering::Relaxed);
            }
        });
        return Some(Load { _tasks: vec![send, hear], bytes });
    }
    let secret = |issuer| Secret { id: [3; 16], key: [4; 32], issuer };
    let mine = secret(true);
    let opened = tokio::join!(conn::dial(near, DIRECT, &mine), conn::accept(far, |_| Some(secret(false))));
    let (Ok((ar, aw)), Ok((br, bw, ..))) = opened else { return None };
    let link = |dialed| Link::for_computers(Medium { kind: "p2p", name: "Wi-Fi".into() }, "s".into(), "s".into(), dialed);
    let ((a, b), (one, two)) = ((link(true), link(false)), (tunnel_of(true, from), tunnel_of(false, to)));
    one.links.add(a.clone());
    two.links.add(b.clone());
    let (id, mut arriving) = (9, two.join(9));
    drop(one.join(id));
    let (hearing, hearing_too, taking) = (one.clone(), two.clone(), two.clone());
    let tasks = vec![
        keep(one.clone().pump()),
        keep(two.pump()),
        keep(async move {
            let mut sent = 0;
            while one.write(id, vec![7; 16 << 10]).await {
                sent += 16 << 10;
                if let Some(copy) = copy.as_mut().filter(|_| sent % BLOCK == 0) {
                    copy.turn().await;
                }
            }
        }),
        keep(async move { a.clone().run(ar, aw, |kind, data| hearing.receive(&a, kind, data)).await }),
        keep(async move { b.clone().run(br, bw, |kind, data| hearing_too.receive(&b, kind, data)).await }),
        keep(async move {
            while let Some(data) = arriving.recv().await {
                count.fetch_add(data.len(), Ordering::Relaxed);
                taking.consumed(id, data.len());
            }
        }),
    ];
    Some(Load { _tasks: tasks, bytes })
}

/// O meio tem o nome do do controle: vão os dois pelo mesmo caminho.
fn tunnel_of(issuer: bool, control: &Arc<Set>) -> Arc<Tunnel> {
    let tunnel = Tunnel::between_computers(issuer, std::net::SocketAddr::from(([127, 0, 0, 1], 9)));
    *tunnel.control.lock().unwrap() = Some(control.clone());
    tunnel
}
