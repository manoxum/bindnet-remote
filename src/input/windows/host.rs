use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Result, ensure};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

use super::{desktop, monitors};
use crate::input::edge::Area;
use crate::input::held::Held;
use crate::input::{Act, Source, keys};
use crate::wire::frames::Side;

pub struct Host {
    /// Frações de píxel por andar.
    rest: Mutex<(f64, f64)>,
    /// O que está premido, para largar tudo ao sair.
    held: Mutex<Held>,
}

impl Host {
    pub fn new(_: PathBuf) -> Host {
        // Sem isto as posições vinham na escala de cada ecrã.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        Host { rest: Mutex::default(), held: Mutex::default() }
    }

    pub fn allowed(&self, _: bool) -> bool {
        true
    }

    pub async fn open(&self, _: bool) -> Result<()> {
        Ok(())
    }

    pub fn close(&self) {}

    pub async fn extension(&self, _: &str, _: crate::input::span::Wanted) -> anyhow::Result<std::sync::Arc<crate::input::Extension>> {
        crate::input::Extension::open(std::path::Path::new("")).await.map(std::sync::Arc::new)
    }
    pub async fn move_extension(&self, _: &str, _: crate::input::span::Wanted) {}
    pub async fn keep_monitors(&self, _: &[String]) {}

    /// O ecrã principal.
    pub async fn screen(&self) -> Result<Source> {
        let (width, height) = main_screen();
        let element = "d3d11screencapturesrc show-cursor=true ! d3d11download".into();
        Ok(Source { element, width, height, keep: None })
    }

    pub async fn act(&self, act: Act) -> Result<()> {
        if let Act::Key(code, down) | Act::Button(code, down) = act {
            self.held.lock().unwrap().set(code, down);
        }
        self.perform(act)
    }

    fn perform(&self, act: Act) -> Result<()> {
        match act {
            Act::Motion(dx, dy) => {
                let mut at = POINT { x: 0, y: 0 };
                unsafe { GetCursorPos(&mut at) };
                let mut rest = self.rest.lock().unwrap();
                let (x, y) = (f64::from(at.x) + f64::from(dx) + rest.0, f64::from(at.y) + f64::from(dy) + rest.1);
                *rest = (x.fract(), y.fract());
                place(x.trunc(), y.trunc())
            }
            Act::Point(x, y) => {
                let (width, height) = main_screen();
                place(x * (width - 1.0), y * (height - 1.0))
            }
            Act::Enter(side, at) => enter(desktop(), side, at),
            Act::EnterScreen(index, side, at) => enter(monitors::list().get(usize::from(index)).map_or_else(desktop, monitors::area), side, at),
            Act::Button(code, down) => send(&[button(code, down)]),
            Act::Scroll(dx, dy) => {
                // Aqui a roda positiva sobe.
                let wheels = [(-dy, MOUSEEVENTF_WHEEL), (dx, MOUSEEVENTF_HWHEEL)];
                send(&wheels.into_iter().filter(|(steps, _)| *steps != 0).map(|(steps, flag)| mouse(0, 0, steps, flag)).collect::<Vec<_>>())
            }
            Act::Key(code, down) => {
                let Some((scan, extended)) = keys::scan(code) else { return Ok(()) };
                let extended = if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
                send(&[key(scan, KEYEVENTF_SCANCODE | extended | if down { 0 } else { KEYEVENTF_KEYUP })])
            }
            Act::Text(text) => {
                let unit = |unit| [key(unit, KEYEVENTF_UNICODE), key(unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)];
                send(&text.replace('\n', "\r").encode_utf16().flat_map(unit).collect::<Vec<_>>())
            }
        }
    }
}

impl Drop for Host {
    /// O programa vai sair: nada pode ficar premido.
    fn drop(&mut self) {
        let held = self.held.get_mut().unwrap_or_else(|poisoned| poisoned.into_inner()).release();
        for act in held {
            let _ = self.perform(act);
        }
    }
}

fn enter(area: Area, side: Side, at: f64) -> Result<()> {
    let (x, y) = area.inside(side, at);
    place(x, y)
}

fn main_screen() -> (f64, f64) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN).into(), GetSystemMetrics(SM_CYSCREEN).into()) }
}

/// Põe o cursor num ponto do conjunto dos ecrãs, sem a aceleração do sistema.
fn place(x: f64, y: f64) -> Result<()> {
    let area = desktop();
    let scale = |at: f64, start: f64, size: f64| (((at - start).clamp(0.0, size - 1.0) * 65536.0 + 32768.0) / size) as i32;
    send(&[mouse(scale(x, area.x, area.width), scale(y, area.y, area.height), 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)])
}

fn button(code: u16, down: bool) -> INPUT {
    let (flag, data) = match (code, down) {
        (272, true) => (MOUSEEVENTF_LEFTDOWN, 0),
        (272, false) => (MOUSEEVENTF_LEFTUP, 0),
        (273, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
        (273, false) => (MOUSEEVENTF_RIGHTUP, 0),
        (274, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
        (274, false) => (MOUSEEVENTF_MIDDLEUP, 0),
        (_, true) => (MOUSEEVENTF_XDOWN, i32::from(code != 275) + 1),
        (_, false) => (MOUSEEVENTF_XUP, i32::from(code != 275) + 1),
    };
    mouse(0, 0, data, flag)
}

fn mouse(dx: i32, dy: i32, data: i32, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn key(scan: u16, flags: u32) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn send(inputs: &[INPUT]) -> Result<()> {
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    ensure!(sent as usize == inputs.len(), "o Windows recusou (ecrã bloqueado ou janela de administrador)");
    Ok(())
}
