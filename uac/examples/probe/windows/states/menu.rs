//! `probe menu`, como SYSTEM, só nos passos 1 e 2. Além do que o outro vê: se Ctrl e Alt estão premidas, quantas vezes
//! houve entrada local e quantos quadrados da imagem mudaram. Nunca outra tecla, e nenhuma imagem sai da memória.
//! Com a sessão bloqueada, ou sem se saber, não lê nada disso e acaba. O passo 3, o da senha ou do PIN, é outra execução.
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_CONTROL, VK_MENU};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

use super::scene::Scene;
use crate::pixels::{TILE, changed, single_colour};
use crate::windows::capture::prepare;
use crate::windows::report::line;
use crate::windows::window::Window;
use crate::windows::{Result, grab, window};

/// Costuma acabar antes, quando o guião o manda parar.
const LONGEST: Duration = Duration::from_secs(300);
const PICTURES: Duration = Duration::from_millis(200);

/// Uma imagem só para comparar com a seguinte.
struct Kept {
    of: Window,
    pixels: Vec<u8>,
}

fn compare(what: &str, kept: &mut Option<Kept>, of: Window) {
    let pixels = match grab::grab(&of) {
        Ok(pixels) => pixels,
        Err(problem) => return line(&format!("{what}: sem imagem ({problem})")),
    };
    let (width, height) = (of.width as usize, of.height as usize);
    let all = width.div_ceil(TILE) * height.div_ceil(TILE);
    match kept.as_ref().filter(|before| before.of == of) {
        None => line(&format!("{what}: primeira imagem, {all} quadrados, de uma só cor: {}", single_colour(&pixels).is_some())),
        Some(before) => {
            let different = changed(&before.pixels, &pixels, width, height).len();
            if different > 0 {
                line(&format!("{what}: mudaram {different} de {all} quadrados"));
            }
        }
    }
    *kept = Some(Kept { of, pixels });
}

fn input() -> Option<u32> {
    let mut about = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: a estrutura é nossa e leva o seu tamanho.
    (unsafe { GetLastInputInfo(&mut about) } != 0).then_some(about.dwTime)
}

pub fn run() -> Result {
    let session = prepare()?;
    let mut scene = Scene::new(session, "passos 1 e 2");
    let (started, mut pictured, mut last, mut inputs) = (Instant::now(), None::<Instant>, None, 0);
    let (mut screen, mut prompt) = (None, None);
    while started.elapsed() < LONGEST {
        let now = scene.look();
        if now.locked {
            line("a sessão bloqueou: acaba aqui");
            break;
        }
        if now.safe && now.unlocked {
            for (what, key) in [("Ctrl", VK_CONTROL), ("Alt", VK_MENU)] {
                // SAFETY: só números.
                let down = unsafe { GetAsyncKeyState(key.into()) } < 0;
                scene.told.tell(what, if down { "premida".into() } else { "solta".into() });
            }
            let at = input();
            if last.is_some() && at != last {
                inputs += 1;
                scene.told.tell("entradas locais", inputs.to_string());
            }
            last = at;
            if pictured.is_none_or(|at| at.elapsed() >= PICTURES) {
                pictured = Some(Instant::now());
                // SAFETY: só números.
                let (width, height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
                let whole = Window { handle: std::ptr::null_mut(), pid: 0, class: String::new(), left: 0, top: 0, width, height };
                compare("imagem do ecrã", &mut screen, whole);
                match window::focused(session) {
                    Ok(one) => compare("imagem do pedido", &mut prompt, one),
                    Err(_) => prompt = None,
                }
            }
        } else {
            (screen, prompt, pictured, last) = (None, None, None, None);
        }
        scene.rest();
    }
    line("fim");
    Ok(())
}
