//! Se o ajudante captaria o pedido neste momento: as mesmas perguntas de `src/windows/observe/request.rs`, com os
//! mesmos cinco pontos, e o que se encontrou em cada um.
use bindnet_uac::view::covers;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint};

use super::scene::Told;
use crate::windows::window;

pub fn tell(told: &mut Told, session: u32, unlocked: bool, menu: bool, name: &dyn Fn(u32) -> String) {
    let prompt = match window::focused(session) {
        Ok(prompt) => prompt,
        Err(why) => {
            told.tell("em foco", format!("não é o pedido ({why})"));
            told.tell("captaria", "não (em foco)".into());
            return;
        }
    };
    told.tell("em foco", format!("é o pedido: {}", window::summary(&prompt)));
    let (width, height) = (prompt.width, prompt.height);
    let (x, y) = (12.min(width / 2), 12.min(height / 2));
    let points = [(width / 2, height / 2), (x, y), (width - 1 - x, y), (x, height - 1 - y), (width - 1 - x, height - 1 - y)];
    let roots = points.map(|(x, y)| {
        // SAFETY: só números; uma janela que saiu dá zero.
        unsafe { GetAncestor(WindowFromPoint(POINT { x: prompt.left + x, y: prompt.top + y }), GA_ROOT) }
    });
    let bare = roots.iter().all(|root| *root == prompt.handle);
    let found = |root| {
        if root == prompt.handle {
            return "o pedido".to_owned();
        }
        window::describe(root).map_or_else(|| "nada".into(), |other| format!("{} {}", name(other.pid), window::summary(&other)))
    };
    told.tell("cinco pontos", if bare { "todos do pedido".into() } else { roots.map(found).join(" | ") });
    let (before, after) = match window::screen(&prompt) {
        Some(screen) => (width >= screen.0 && height >= screen.1, covers((width, height), screen)),
        None => (true, true),
    };
    let could = |over: bool, menu: bool| if unlocked && bare && !over && !menu { "sim" } else { "não" };
    told.tell("captaria", format!("{} (66bba79: {}; cobre o ecrã: {after}, antes {before})", could(after, menu), could(before, false)));
}
