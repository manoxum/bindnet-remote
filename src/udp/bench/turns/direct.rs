//! A internet direta a sério, entre dois computadores: encontram-se como no programa, com os
//! endereços trocados por ficheiros numa pasta que os dois veem (ou copiados à mão por ssh).
//! `BENCH_DIR=<pasta> BENCH_SIDE=mede|responde cargo test --release udp::bench::turns::direct -- --ignored --nocapture`;
//! `BENCH_STUN` muda o servidor, `BENCH_MBPS` o débito da imagem, `BENCH_NAME` o nome da medida.
use std::path::PathBuf;
use std::time::Duration;

use bindnet_p2p::meeting::Meeting;
use bindnet_p2p::path::routes::Routes;
use tokio::time::{sleep, timeout};

use super::{Load, answer, end, measure};
use crate::link::{Link, Medium, Session, Set};
use crate::net::interfaces;
use crate::udp::serve;
use crate::udp::session::beside;
use crate::udp::tests::until;
use crate::wire::conn::{self, DIRECT, Secret};

fn told(name: &str, usual: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| usual.into())
}

/// O que o outro lado deixou na pasta.
async fn theirs(path: PathBuf) -> Routes {
    let read = async {
        loop {
            if let Some(routes) = std::fs::read(&path).ok().and_then(|data| Routes::read(&data).ok()) {
                return routes;
            }
            sleep(Duration::from_millis(100)).await;
        }
    };
    timeout(Duration::from_secs(120), read).await.expect("o outro lado não apareceu")
}

#[tokio::test]
#[ignore = "bancada manual: precisa de dois computadores"]
async fn direct() {
    let Ok(folder) = std::env::var("BENCH_DIR").map(PathBuf::from) else { return };
    let measures = told("BENCH_SIDE", "mede") == "mede";
    let (mine, other) = if measures { ("mede.json", "responde.json") } else { ("responde.json", "mede.json") };
    let local: Vec<_> = interfaces::physical().iter().map(|interface| interface.ip()).collect();
    let started = tokio::time::Instant::now();
    let meeting = Meeting::prepare(&told("BENCH_STUN", "stun.cloudflare.com:3478"), &local, true, &|_| true).await.expect("sem UDP");
    println!("STUN e endereços: {} ms, só ao ligar", started.elapsed().as_millis());
    // Escreve-se ao lado e muda-se o nome: o outro nunca lê metade.
    let draft = folder.join(format!("{mine}.novo"));
    std::fs::write(&draft, meeting.routes(1).encode()).unwrap();
    std::fs::rename(&draft, folder.join(mine)).unwrap();
    let theirs = theirs(folder.join(other)).await;
    let started = tokio::time::Instant::now();
    let direct = meeting.join(&theirs, measures).await.unwrap_or_else(|reason| panic!("não se encontraram: {reason:?}"));
    // Por dentro, o mesmo aperto de mão do programa: por aqui vão os ficheiros.
    let secret = Secret { id: [1; 16], key: [2; 32], issuer: measures };
    let raw = Box::new(direct.stream);
    let (reader, writer) = match measures {
        true => conn::dial(raw, DIRECT, &secret).await.expect("aperto de mão"),
        false => conn::accept(raw, |_| Some(secret.clone())).await.map(|(reader, writer, ..)| (reader, writer)).expect("aperto de mão"),
    };
    let session = beside(&direct.bond).await.expect("sem ligações separadas");
    println!("encontro: {} ms", started.elapsed().as_millis());
    let (links, base) = (Set::new(measures), Link::new(Medium { kind: "p2p", name: "Internet direta".into() }, "p2p".into(), "p2p".into(), measures));
    let (inbox, ears) = end(measures);
    inbox.on(&links);
    links.add(base.clone());
    let main = base.clone();
    tokio::spawn(async move { main.run(reader, writer, |_, _| {}).await });
    let (all, heard, direct_link) = (links.clone(), inbox.clone(), base.clone());
    tokio::spawn(async move { serve(&direct_link, session, &all, &heard).await });
    until(|| links.of(Session::Control).is_some_and(|link| link.udp)).await;
    match measures {
        true => measure(links, ears, &[(&told("BENCH_NAME", "p2p"), Duration::from_millis(8))], Duration::from_secs(30)).await,
        false => answer(links, ears, Load { picture: told("BENCH_MBPS", "5").parse().unwrap(), files: 1.0 }).await,
    }
    let _ = std::fs::remove_file(folder.join(mine));
}
