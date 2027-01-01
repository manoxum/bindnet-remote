//! A doca sem abrir janelas: o que diz, onde põe cada coisa e como se vê.
use std::time::Instant;

use windows_sys::Win32::Graphics::Gdi::*;

use super::base::opens;
use super::dock::motion::Shown;
use super::draw::{View, measure, orb};
use super::layout::{Plan, plan};
use super::scene::{self, Press, Scene};
use super::wall::{Say, Wall};

fn all() -> Vec<(&'static str, Scene)> {
    let name = "Portátil da Oficina";
    let mut asked = Wall::new(name);
    (asked.say, asked.refusable, asked.ready) = (Say::Asked, true, true);
    vec![
        ("comandos", scene::deck(name, "Rede local · 12 ms · 3 pessoas", true)),
        ("contagem", scene::countdown(299)),
        ("uac", scene::wall(&asked)),
        ("bloqueio", scene::wall(&Wall::new(name))),
        ("sem-imagem", scene::late()),
        ("parada", scene::stopped()),
        ("volta", scene::back(name)),
        ("sair", scene::exit()),
        ("aviso", scene::told("O acordo de controle não inclui ver o ecrã.")),
    ]
}

/// Cada letra com metade do tamanho dela de largura.
fn rough(dots: i32) -> impl Fn(&str, (i32, i32)) -> i32 {
    move |text, (size, _)| text.chars().count() as i32 * size * dots / 192
}

#[test]
fn nothing_leaves_the_dock_or_covers_something_else() {
    for (width, dots) in [(1280, 96), (1920, 96), (1920, 144), (3840, 192), (1080, 96)] {
        for (name, scene) in all() {
            let Plan { height, orb, clock, title, note, buttons } = plan(&scene, width, dots, rough(dots));
            let orb = [orb[0], orb[1], orb[0] + orb[2], orb[1] + orb[2]];
            let mut parts = vec![orb, title, note];
            parts.extend(scene.clock.map(|_| clock));
            parts.extend(&buttons);
            for (at, one) in parts.iter().enumerate() {
                assert!(one[0] >= 0 && one[1] >= 0 && one[2] <= width && one[3] <= height, "{name} {width}x{dots}: {one:?}");
                let over = |other: &[i32; 4]| one[0] < other[2] && other[0] < one[2] && one[1] < other[3] && other[1] < one[3];
                assert!(!parts[at + 1..].iter().any(over), "{name} {width}x{dots}: {parts:?}");
            }
            assert_eq!(buttons.len(), scene.buttons.len());
        }
    }
}

#[test]
fn a_press_survives_the_trip_to_the_window() {
    for (_, scene) in all() {
        for button in scene.buttons {
            assert_eq!(Press::of(button.press as usize), Some(button.press));
        }
    }
    assert_eq!(Press::of(0), None);
}

#[test]
fn it_rises_from_the_base_of_its_own_monitor_and_goes_when_the_mouse_leaves() {
    let scene = scene::deck("nó", "", true);
    let plan = plan(&scene, 1920, 96, rough(96));
    let tall = plan.height;
    let mut shown = Shown { scene, plan, dots: 96, hover: None, tall: 0, wanted: tall, away: 0, since: Instant::now(), calm: false };
    let area = (100, 50, 1920, 1080);
    let (base, out) = ((1060, 1129), (1060, 400));
    for _ in 0..20 {
        let step = shown.step(area, base);
        assert!(step.place[1] + step.place[3] == 1130 && !step.leaves);
    }
    assert_eq!(shown.tall, tall);
    assert_eq!((0..40).filter(|_| shown.step(area, out).leaves).count(), 1, "diz-se uma só vez");
    shown.wanted = 0;
    (0..20).for_each(|_| drop(shown.step(area, out)));
    assert_eq!(shown.tall, 0);
}

#[test]
fn only_the_middle_of_the_last_line_opens_the_commands() {
    let size = (1920, 1080);
    assert!(opens((960, 1079), size) && opens((870, 1079), size) && opens((1050, 1079), size));
    assert!(!opens((860, 1079), size) && !opens((1060, 1079), size), "é da barra de tarefas do outro");
    assert!(!opens((960, 1078), size));
}

#[test]
fn the_orb_only_moves_while_no_image_comes() {
    for (name, scene) in all() {
        let plan = plan(&scene, 1920, 96, rough(96));
        let shown = Shown { scene, plan, dots: 96, hover: None, tall: 0, wanted: 0, away: 0, since: Instant::now(), calm: false };
        assert_eq!(shown.moves(), ["sem-imagem", "parada"].contains(&name), "{name}");
    }
}

/// Com `BINDNET_DOCK_SHOTS=<pasta>`, escreve cada cena como se vê no monitor.
#[test]
fn shots_when_asked() {
    let Ok(folder) = std::env::var("BINDNET_DOCK_SHOTS") else { return };
    let (width, dots) = (1280, 96);
    for (name, scene) in all() {
        // SAFETY: desenho em memória; tudo se apaga no fim.
        let (height, pixels) = unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let plan = plan(&scene, width, dots, |text, letter| measure(dc, dots, text, letter));
            let mut about: BITMAPINFO = std::mem::zeroed();
            about.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            (about.bmiHeader.biWidth, about.bmiHeader.biHeight) = (width, -plan.height);
            (about.bmiHeader.biPlanes, about.bmiHeader.biBitCount) = (1, 32);
            let mut bits = std::ptr::null_mut();
            let map = CreateDIBSection(dc, &about, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            let old = SelectObject(dc, map);
            View { scene: &scene, plan: &plan, width, dots, hover: None, seconds: 1.0 }.paint(dc);
            GdiFlush();
            let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), (width * plan.height * 4) as usize).to_vec();
            SelectObject(dc, old);
            DeleteObject(map);
            DeleteDC(dc);
            (plan.height, pixels)
        };
        let mut file = b"BM".to_vec();
        file.extend((54 + pixels.len() as u32).to_le_bytes());
        for part in [0u32, 54, 40, width as u32, -height as u32, 0x0020_0001, 0, pixels.len() as u32, 0, 0, 0, 0] {
            file.extend(part.to_le_bytes());
        }
        file.extend(pixels);
        std::fs::write(format!("{folder}/{name}.bmp"), file).expect("a pasta existe");
    }
}

/// O fio que o desenha é o que leva o rato ao outro computador: o orbe maior não o pode prender.
#[test]
#[ignore = "é uma medida: corre-se com --release"]
fn the_largest_orb_is_quick() {
    let mood = orb::Mood { ring: None, tone: scene::Tone::Plain, still: false, badge: true, seconds: 1.0 };
    let from = Instant::now();
    (0..50).for_each(|_| drop(std::hint::black_box(orb::draw(256, &mood))));
    println!("orbe de 256: {:.2} ms", from.elapsed().as_secs_f64() * 20.0);
}
