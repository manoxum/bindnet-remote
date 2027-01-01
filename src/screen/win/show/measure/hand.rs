//! A janela verdadeira com um rato e um teclado a mexer: ocupa o ecrã uns 15 segundos e usa o rato.
//! `BINDNET_JANELA` = caminho do programa; `cargo test a_person_uses -- --ignored --nocapture`.
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, channel, unbounded_channel};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

use super::source::encoded;
use super::touch::*;
use super::{NAME, launch};
use crate::appwindow::protocol::VIEWER_MARK;
use crate::screen::viewer::{Event, Screen, Viewer};
use crate::screen::win::device::Runtime;
use crate::wire::frames::*;

/// O que a janela disse entretanto; `None`: fechou.
async fn heard(from: &mut UnboundedReceiver<Event>) -> Option<Vec<(u8, Vec<u8>)>> {
    let mut all = vec![];
    while let Ok(Some(event)) = tokio::time::timeout(Duration::from_millis(400), from.recv()).await {
        match event {
            Event::Frame { kind, data, .. } => all.push((kind, data)),
            Event::Closed { .. } => return None,
            _ => {}
        }
    }
    Some(all)
}

/// O maior pacote à espera: cresce com o que se ouve.
fn largest(sound: &mut tokio::sync::mpsc::Receiver<Vec<u8>>) -> usize {
    std::iter::from_fn(|| sound.try_recv().ok()).map(|packet| packet.len()).max().unwrap_or(0)
}

async fn open(viewer: &Viewer, from: &mut UnboundedReceiver<Event>, image: &[u8]) -> Screen {
    let monitor = crate::input::monitor_list().into_iter().find(|monitor| monitor.primary).unwrap();
    viewer.open_projected("nó", NAME, &monitor.name).unwrap();
    let Some(Event::Opened { screen, .. }) = from.recv().await else { panic!("não abriu") };
    let asked = heard(from).await.unwrap();
    let (_, view) = asked.iter().find(|(kind, _)| *kind == VIEW).expect("não pediu a imagem");
    println!("pedido: {}", String::from_utf8_lossy(view));
    screen.send(VIDEO, image);
    heard(from).await.unwrap();
    assert_eq!(title_in_front(), format!("{VIEWER_MARK}{NAME}"), "a janela não ficou com o teclado");
    screen
}

fn photo(name: &str) {
    let Ok(folder) = std::env::var("BINDNET_FOTOS") else { return };
    let take = format!(
        "Add-Type -AssemblyName System.Drawing,System.Windows.Forms; $b=[Windows.Forms.Screen]::PrimaryScreen.Bounds; \
         $i=New-Object Drawing.Bitmap $b.Width,$b.Height; [Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size); $i.Save('{folder}\\{name}.png')"
    );
    std::process::Command::new("powershell").args(["-NoProfile", "-Command", &take]).status().unwrap();
}

#[tokio::test]
#[ignore = "ocupa o ecrã e mexe o rato"]
async fn a_person_uses_the_window() {
    // SAFETY: antes de haver janelas neste processo.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let _runtime = Runtime::start().unwrap();
    let image = encoded(1).remove(0);
    let (events, mut from) = unbounded_channel();
    let viewer = Viewer::start(events, launch).await.unwrap();
    let screen = open(&viewer, &mut from, &image).await;

    move_to((960, 540));
    click();
    wheel(1);
    key(0x1e, true);
    key(0x1e, false);
    let said = heard(&mut from).await.unwrap();
    let only = |wanted: u8| said.iter().filter(|(kind, _)| *kind == wanted).map(|(_, data)| data.clone()).collect::<Vec<_>>();
    assert_eq!(only(BUTTON), [vec![1, 16, 1], vec![1, 16, 0]]);
    assert_eq!(only(KEY), [vec![0, 30, 1], vec![0, 30, 0]]);
    assert_eq!(only(SCROLL), [[0i32.to_be_bytes(), (-120i32).to_be_bytes()].concat()]);
    println!("ponteiro ao centro: {:?}", only(POINTER).last().unwrap());

    let (feed, mut sound) = channel(400);
    std::thread::spawn(move || crate::sound::win::capture::run(&feed));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = largest(&mut sound);
    for packet in tone() {
        screen.send(AUDIO, &packet);
        tokio::time::sleep(Duration::from_millis(4)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let during = largest(&mut sound);
    drop(sound);
    println!("som à saída: pacotes até {before} octetos antes do tom e {during} durante");
    // O Opus gasta 3 octetos num bloco de silêncio: com outro som a tocar aqui, o ensaio não prova nada.
    assert!(before > 20 || during > before * 3, "o tom não se ouviu");

    screen.send(VIEW_INFO, r#"{"width":0,"height":0,"hint":"Para sair da projeção, mantenha a tecla Esc premida durante 3 segundos."}"#.as_bytes());
    tokio::time::sleep(Duration::from_millis(300)).await;
    photo("dica");
    screen.send(VIEW_INFO, br#"{"width":0,"height":0,"unseen":20}"#);
    screen.send(UAC_REFUSE, &[1]);
    tokio::time::sleep(Duration::from_millis(1400)).await;
    photo("uac");
    let (area, dots) = note().expect("sem aviso");
    move_to((area.right - 243 * dots / 96, (area.top + area.bottom) / 2));
    click();
    let said = heard(&mut from).await.unwrap();
    assert!(said.iter().any(|(kind, _)| *kind == UAC_REFUSE), "«Abortar pedido» não saiu: {said:?}");
    assert!(!said.iter().any(|(kind, _)| *kind == BUTTON), "o clique no aviso passou para o outro");
    screen.send(VIEW_INFO, br#"{"width":0,"height":0,"unseen":0}"#);
    screen.send(VIEW_INFO, br#"{"width":0,"height":0,"countdown":299}"#);
    tokio::time::sleep(Duration::from_millis(300)).await;
    photo("queda");
    let (area, dots) = note().expect("sem contagem");
    move_to(((area.left + area.right) / 2, area.bottom - 54 * dots / 96));
    click();
    assert!(heard(&mut from).await.is_none(), "«Encerrar agora» não fechou");

    let _screen = open(&viewer, &mut from, &image).await;
    key(0x38, true);
    key(0x3e, true);
    key(0x3e, false);
    key(0x38, false);
    assert!(heard(&mut from).await.is_none(), "Alt+F4 não fechou");
}
