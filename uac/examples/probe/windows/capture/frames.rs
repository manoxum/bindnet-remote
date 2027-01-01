//! Até 15 s, 10 imagens por segundo. Cada uma só conta se, antes e depois, a janela for a mesma.
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

use super::super::grab::grab;
use super::super::report::line;
use super::super::window::{self, Window};
use super::super::{Result, consent, folder};
use super::{CAPTURE, secure};
use crate::pixels;

mod tally;

fn target(session: u32) -> std::result::Result<Window, String> {
    if !secure() {
        return Err("a secretária ativa não é a Winlogon".into());
    }
    window::asking(session)
}

fn save(pixels: &[u8], window: &Window) -> Result {
    let path = folder::path()?.join("first.bmp");
    std::fs::write(path, pixels::bmp(pixels, window.width, window.height)).map_err(|problem| format!("gravar a imagem: {problem}"))
}

pub fn run(session: u32) -> Result {
    let mut tally = tally::Tally::new();
    let (mut previous, mut why, mut most): (Option<tally::Previous>, String, usize) = (None, String::new(), 0);
    let (seen, mut counted) = (Instant::now(), None::<Instant>);
    while seen.elapsed() < CAPTURE {
        let turn = Instant::now();
        if counted.is_none_or(|at| at.elapsed() >= Duration::from_millis(500)) {
            counted = Some(turn);
            let now = consent::named(session);
            if now.len() > most {
                most = now.len();
                line(&format!("consent.exe ao mesmo tempo: {most} {now:?}"));
            }
            if now.is_empty() {
                line("o consent.exe saiu");
                break;
            }
        }
        let grabbed = target(session).and_then(|before| {
            let clock = Instant::now();
            let image = grab(&before)?;
            let took = clock.elapsed();
            match target(session) {
                Ok(after) if after == before => Ok((before, image, took)),
                _ => Err("a janela mudou durante a captura: imagem deitada fora".into()),
            }
        });
        match grabbed {
            Ok((window, image, took)) => {
                why.clear();
                if previous.is_none() {
                    // SAFETY: só se pergunta por um identificador de janela.
                    let dpi = unsafe { GetDpiForWindow(window.handle) };
                    let age = consent::age(window.pid).map_or("?".into(), |age| age.to_string());
                    line(&format!("primeira imagem {} ms depois de visto o consent.exe ({age} ms depois de nascer)", seen.elapsed().as_millis()));
                    line(&format!("janela: {}, {dpi} DPI", window::summary(&window)));
                    line(&format!("janelas visíveis do consent.exe: {:?}", window::listed(&consent::named(session))));
                    save(&image, &window)?;
                }
                tally.add(&image, &window, took, previous.as_ref());
                previous = Some((image, window.width, window.height));
            }
            // Só se regista quando o motivo muda.
            Err(reason) if reason != why => {
                line(&reason);
                line(&format!("janelas visíveis do consent.exe: {:?}", window::listed(&consent::named(session))));
                why = reason;
            }
            Err(_) => {}
        }
        // Antes da primeira imagem tenta-se mais depressa, para medir quando aparece.
        let pace = Duration::from_millis(if previous.is_some() { 100 } else { 20 });
        std::thread::sleep(pace.saturating_sub(turn.elapsed()));
    }
    tally.finish(most);
    Ok(())
}
