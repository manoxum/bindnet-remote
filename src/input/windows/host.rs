use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::Result;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

use super::cursor::Cursor;
use super::elevated::{follow, make_way};
use super::events::{button, key, mouse, send};
use super::theme::{self, Theme};
use super::{desktop, monitors};
use crate::input::edge::{Area, fence};
use crate::input::held::Held;
use crate::input::{Act, Source, keys};
use crate::wire::frames::Side;

pub struct Host {
    /// Frações de píxel por andar.
    rest: Mutex<(f64, f64)>,
    /// O que está premido, para largar tudo ao sair.
    held: Mutex<Held>,
    cursor: Cursor,
    theme: Theme,
}

impl Host {
    pub fn new(_: PathBuf) -> Host {
        // Sem isto as posições vinham na escala de cada ecrã.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        theme::reload();
        Host { rest: Mutex::default(), held: Mutex::default(), cursor: Cursor::default(), theme: Theme::default() }
    }

    pub fn allowed(&self, _: bool) -> bool {
        true
    }

    pub async fn open(&self, _: bool) -> Result<()> {
        Ok(())
    }

    /// Já não há quem controle.
    pub fn close(&self) {
        self.theme.take_off();
        self.cursor.restore();
    }

    /// Ninguém está cá dentro: a seta volta a ser a da pessoa.
    pub fn left(&self) {
        self.theme.take_off();
    }

    pub async fn extension(&self, _: &str, _: crate::input::span::Wanted) -> anyhow::Result<std::sync::Arc<crate::input::Extension>> {
        crate::input::Extension::open(std::path::Path::new("")).await.map(std::sync::Arc::new)
    }
    pub async fn move_extension(&self, _: &str, _: crate::input::span::Wanted) {}
    pub async fn keep_monitors(&self, _: &[String]) {}
    pub async fn drop_monitor(&self, _: &str) {}

    /// O ecrã principal.
    pub async fn screen(&self) -> Result<Source> {
        let (width, height) = monitors::main_screen();
        let element = "screen".into();
        Ok(Source { element, width, height, keep: None })
    }

    pub async fn act(&self, act: Act) -> Result<()> {
        if let Act::Key(code, down) | Act::Button(code, down) = act {
            self.held.lock().unwrap().set(code, down);
        }
        self.perform(act)
    }

    fn perform(&self, act: Act) -> Result<()> {
        if let Act::Motion(..) | Act::Point(..) | Act::Enter(..) | Act::EnterScreen(..) = act {
            self.cursor.show();
            self.theme.wear();
        }
        match act {
            Act::Motion(dx, dy) => {
                let mut at = POINT { x: 0, y: 0 };
                anyhow::ensure!(unsafe { GetCursorPos(&mut at) } != 0, "o Windows não diz onde está o cursor (ecrã seguro)"); // a contar do zero, saltava para o canto
                let mut rest = self.rest.lock().unwrap();
                let to = (f64::from(at.x) + f64::from(dx) + rest.0, f64::from(at.y) + f64::from(dy) + rest.1);
                // O empurrão conta por onde se queria ir: já cortado pela cerca nunca saía do ecrã.
                crate::appwindow::windows::shoved(to.0 as i32, to.1 as i32);
                let (x, y) = fence::hold(to);
                *rest = (x.fract(), y.fract());
                place((x.trunc(), y.trunc()))
            }
            Act::Point(x, y) => {
                let (width, height) = monitors::main_screen();
                place(fence::hold((x * (width - 1.0), y * (height - 1.0))))
            }
            Act::Enter(side, at) => place(fence::landing(desktop(), side, at)),
            Act::EnterScreen(index, side, at) => enter(monitors::list().get(usize::from(index)).map_or_else(desktop, monitors::area), side, at),
            Act::Button(code, down) => {
                // Um arrasto feito com este botão é de outro nó: não solta janelas.
                crate::appwindow::windows::remote_button(code, down);
                if down {
                    make_way();
                }
                send(&[button(code, down)])
            }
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
        self.theme.take_off();
        self.cursor.restore();
    }
}

fn enter(area: Area, side: Side, at: f64) -> Result<()> {
    place(fence::hold(area.inside(side, at)))
}

/// Põe o cursor num ponto do conjunto dos ecrãs, sem a aceleração do sistema.
fn place((x, y): (f64, f64)) -> Result<()> {
    if follow(x, y) {
        return Ok(());
    }
    let area = desktop();
    let scale = |at: f64, start: f64, size: f64| (((at - start).clamp(0.0, size - 1.0) * 65536.0 + 32768.0) / size) as i32;
    send(&[mouse(scale(x, area.x, area.width), scale(y, area.y, area.height), 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK)])
}
