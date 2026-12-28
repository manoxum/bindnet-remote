//! Põe o monitor virtual do lado escolhido na grelha, só enquanto a sessão durar
//! (configuração temporária do GNOME, que não fica gravada).
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::sync::{Mutex, MutexGuard};
use tokio::time::sleep;
use zbus::Connection;
use zbus::zvariant::Value;

use super::super::mirror::{self, DISPLAY, Logical, Monitor, PATH};
use super::cell::{self, beyond};
use super::{arrange, intact, jumps};
use crate::input::span::Wanted;

/// Não grava: acaba com o monitor.
const TEMPORARY: u32 = 1;

/// Tempo sem mudanças para se poder mexer.
pub const STEADY: Duration = Duration::from_millis(1200);
/// Com o monitor acabado de criar, chega uma pausa curta.
const APPEARED: Duration = Duration::from_millis(300);
const ATTEMPTS: usize = 10;

/// Uma mudança de monitores de cada vez, incluindo fechar o monitor extra.
static TURN: Mutex<()> = Mutex::const_new(());

pub async fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().await
}

/// Ficou por arrumar o que a grelha pede.
static STUCK: AtomicBool = AtomicBool::new(false);

/// O aviso para o painel; vazio se a disposição está como se pediu.
pub fn notice() -> &'static str {
    said(STUCK.load(Ordering::Relaxed))
}

fn said(stuck: bool) -> &'static str {
    match stuck {
        true => {
            "Os ecrãs não mudam de sítio: um monitor extra já saiu nesta sessão do GNOME. Termine a sessão do GNOME e volte a entrar; a passagem do rato já segue a grelha."
        }
        false => "",
    }
}

/// x, y, largura e altura no ambiente de trabalho.
pub type Rect = (i32, i32, i32, i32);

/// Só enquanto nenhum monitor virtual tiver saído (ver `intact`, que `rearrange` confirma).
pub async fn beside(name: &str, wanted: &Wanted) -> Result<()> {
    if wanted.cell == (0, 0) && wanted.side.is_none() {
        jumps::publish(name, vec![]);
        return Ok(());
    }
    let placed = rearrange(APPEARED, |names, rects, primary| target(names, rects, primary, name, wanted).map(|(_, spots)| spots)).await;
    // O que não se pôde arrumar fica a cargo do salto do ponteiro.
    leap(name, wanted).await?;
    placed
}

async fn leap(name: &str, wanted: &Wanted) -> Result<()> {
    let (_, monitors, logical) = mirror::state(&Connection::session().await?).await?;
    let (names, rects, primary) = read(&monitors, &logical)?;
    let found = target(&names, &rects, primary, name, wanted).map(|(ours, spots)| jumps::between(&rects, &spots, ours));
    jumps::publish(name, found.unwrap_or_default());
    Ok(())
}

/// Qual é o monitor extra e onde a grelha quer cada um.
fn target(names: &[Vec<String>], rects: &[Rect], primary: usize, name: &str, wanted: &Wanted) -> Option<(usize, Vec<(i32, i32)>)> {
    let rects = &arrange::physical(names, rects, &wanted.saved);
    let ours = names.iter().position(|other| other.iter().any(|monitor| monitor == name))?;
    let spots = match wanted.cell {
        (0, 0) => beyond(rects, ours, wanted.side?),
        _ => cell::spots(names, rects, (ours, primary), wanted),
    };
    Some((ours, spots))
}

type Read = (Vec<Vec<String>>, Vec<Rect>, usize);

fn read(monitors: &[Monitor], logical: &[Logical]) -> Result<Read> {
    let rects = logical.iter().map(|screen| rect(screen, monitors)).collect::<Result<Vec<_>>>()?;
    let names = logical.iter().map(|screen| screen.5.iter().map(|monitor| monitor.0.clone()).collect()).collect();
    Ok((names, rects, logical.iter().position(|screen| screen.4).unwrap_or(0)))
}

/// Espera que os monitores assentem, lê a disposição, deixa `decide` escolher as posições e aplica-as, se mudarem.
pub async fn rearrange(steady: Duration, decide: impl FnOnce(&[Vec<String>], &[Rect], usize) -> Option<Vec<(i32, i32)>>) -> Result<()> {
    let _turn = turn().await;
    let bus = Connection::session().await?;
    let mut before = mirror::state(&bus).await?.0;
    let mut settled = None;
    for _ in 0..ATTEMPTS {
        sleep(steady).await;
        let now = mirror::state(&bus).await?;
        if now.0 == before {
            settled = Some(now);
            break;
        }
        before = now.0;
    }
    let (serial, monitors, logical) = settled.context("os monitores não param de mudar")?;
    let (names, rects, primary) = read(&monitors, &logical)?;
    let Some(spots) = decide(&names, &rects, primary) else { return Ok(()) };
    if spots.iter().zip(&rects).all(|(spot, rect)| *spot == (rect.0, rect.1)) {
        STUCK.store(false, Ordering::Relaxed);
        return Ok(());
    }
    let layout = logical
        .iter()
        .zip(spots)
        .map(|((_, _, scale, transform, primary, outputs, _), (x, y))| {
            let outputs = outputs.iter().map(|monitor| Ok((monitor.0.clone(), current_mode(&monitor.0, &monitors)?.0.clone(), HashMap::new())));
            Ok((x, y, *scale, *transform, *primary, outputs.collect::<Result<Vec<(String, String, HashMap<&str, Value>)>>>()?))
        })
        .collect::<Result<Vec<_>>>()?;
    if !intact::intact().await {
        eprintln!("os ecrãs ficam como estão: já saiu um monitor extra nesta sessão do GNOME");
        STUCK.store(true, Ordering::Relaxed);
        return Ok(());
    }
    bus.call_method(Some(DISPLAY), PATH, Some(DISPLAY), "ApplyMonitorsConfig", &(serial, TEMPORARY, layout, HashMap::<&str, Value>::new())).await?;
    Ok(())
}

fn current_mode<'a>(name: &str, monitors: &'a [Monitor]) -> Result<&'a mirror::Mode> {
    let monitor = monitors.iter().find(|monitor| monitor.0.0 == name).context("monitor sem descrição")?;
    monitor.1.iter().find(|mode| mode.6.contains_key("is-current")).context("monitor sem modo atual")
}

fn rect(screen: &Logical, monitors: &[Monitor]) -> Result<Rect> {
    let (x, y, scale, transform, _, names, _) = screen;
    let mode = current_mode(&names.first().context("ecrã sem monitor")?.0, monitors)?;
    let (width, height) = ((f64::from(mode.1) / scale).round() as i32, (f64::from(mode.2) / scale).round() as i32);
    // Transformações ímpares são rotações de um quarto de volta.
    Ok(if transform % 2 == 1 { (*x, *y, height, width) } else { (*x, *y, width, height) })
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_screens_left_in_place_are_reported() {
        assert!(super::said(false).is_empty() && super::said(true).contains("GNOME"));
    }
}
