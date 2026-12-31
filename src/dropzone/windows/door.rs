//! A zona da porta: nasce com o círculo «Enviar para», registada antes de ele se ver, e morre com
//! ele. É do fio da porta: o centro só responde quando ela pergunta, e não a fecha.
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};

use tokio::sync::oneshot;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::{CENTRED, NOTIFY, held};
use crate::appwindow::log::note_as;
use crate::appwindow::system::Moved;
use crate::appwindow::windows::{buttons, tell};
use crate::dropzone::{Given, Zone, drop_target};
use crate::input::edge::{Area, door, door::life};
use crate::wire::frames::Side;

type Answer = Option<(Zone, oneshot::Sender<Given>)>;
/// Os lados com zona, e a resposta do centro à espera de que o fio da porta a leia.
static OPEN: AtomicU8 = AtomicU8::new(0);
static MAIL: Mutex<Answer> = Mutex::new(None);

fn mail() -> MutexGuard<'static, Answer> {
    MAIL.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn is_open(side: Side) -> bool {
    OPEN.load(Ordering::Relaxed) & (1 << side as u8) != 0
}

/// Entrega a resposta à zona desse lado; sem zona, devolve o canal.
pub fn hand(zone: &Zone, done: oneshot::Sender<Given>) -> Option<oneshot::Sender<Given>> {
    let mut mail = mail();
    if !is_open(zone.side) {
        return Some(done);
    }
    *mail = Some((zone.clone(), done));
    None
}

pub struct Catch {
    window: HWND,
    target: Option<drop_target::Registered>, // `None` só depois de destruída
    side: Side,
    screen: Area,
    life: life::Life,
    take: Option<bool>,
    reply: Option<oneshot::Sender<Given>>,
}

impl Catch {
    /// No fio da porta, que atende as mensagens dela.
    pub fn open(side: Side, screen: Area) -> Option<Catch> {
        let [left, top, right, bottom] = door::rect(screen, side);
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        let (none, menu) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: a janela é deste fio, que fica com ela até a destruir; os textos acabam em zero.
        let (window, target) = unsafe {
            let flags = WS_POPUP | CENTRED | NOTIFY;
            let window = CreateWindowExW(style, w!("STATIC"), w!(""), flags, left, top, right - left, bottom - top, none, menu, none, std::ptr::null());
            if window.is_null() {
                return None;
            }
            SetLayeredWindowAttributes(window, 0, 1, LWA_ALPHA);
            let zone = Zone { side, text: String::new(), accepts: true, carries: false, take: false };
            let Some(target) = drop_target::register(window, &zone) else {
                note_as("borda", "zona de largar não registada como destino");
                DestroyWindow(window);
                return None;
            };
            ShowWindow(window, SW_SHOWNOACTIVATE);
            (window, target)
        };
        buttons::strip_opened(window);
        OPEN.fetch_or(1 << side as u8, Ordering::Relaxed);
        note_as("borda", &format!("zona de largar criada na borda {side:?}; {}", buttons::state()));
        Some(Catch { window, target: Some(target), side, screen, life: life::Life::default(), take: None, reply: None })
    }

    /// Um passo do relógio; `false`: pode ir, com o círculo.
    pub fn step(&mut self, wanted: bool) -> bool {
        self.answered();
        let Some(target) = self.target.as_ref() else { return wanted };
        let (over, files, left) = target.seen();
        let mut at = POINT { x: 0, y: 0 };
        // SAFETY: `at` é nosso.
        unsafe { GetCursorPos(&mut at) };
        let at_edge = door::at_edge(self.screen, self.side, at.x.into(), at.y.into());
        let seen = life::Seen { over, files, left, at_edge, carrying: held::is_carrying(), answer: self.take };
        match self.life.step(seen) {
            life::Act::Nothing => (),
            life::Act::Ask => tell(Moved::Held(self.side)),
            life::Act::Cancel => {
                target.begin_take();
                crate::dropzone::cancel_drag();
            }
            life::Act::Caught => {
                if let Some(paths) = target.gone() {
                    note_as("borda", &format!("arrasto apanhado na zona: {} ficheiros", paths.len()));
                    self.give(Given::Caught(paths));
                }
            }
        }
        self.dropped();
        self.life.stays(wanted)
    }

    fn answered(&mut self) {
        let mut mail = mail();
        if mail.as_ref().is_none_or(|(zone, _)| zone.side != self.side) {
            return;
        }
        let Some((zone, reply)) = mail.take() else { return };
        self.target.iter().for_each(|target| target.allow(zone.accepts, zone.carries));
        (self.take, self.reply) = (Some(zone.take), Some(reply));
    }

    /// O que o sistema entregou desde o último passo: largado, ou levado pelo extremo.
    fn dropped(&mut self) {
        let Some(given) = self.target.as_ref().and_then(drop_target::Registered::take) else { return };
        if let Given::Drop(paths) | Given::Carry(paths) = &given {
            note_as("borda", &format!("largado na zona, ou levado por ela: {} ficheiros", paths.len()));
        }
        self.life.finish();
        self.give(given);
    }

    fn give(&mut self, given: Given) {
        match (self.reply.take(), given) {
            (Some(reply), given) => drop(reply.send(given)),
            (None, Given::Drop(paths)) => tell(Moved::Files { side: self.side, paths }),
            _ => {}
        }
    }
}

impl Drop for Catch {
    fn drop(&mut self) {
        let mut mail = mail();
        OPEN.fetch_and(!(1 << self.side as u8), Ordering::Relaxed);
        mail.take_if(|(zone, _)| zone.side == self.side);
        drop(mail);
        self.dropped();
        self.target = None;
        // SAFETY: a janela é do fio da porta, o mesmo que a larga.
        unsafe { DestroyWindow(self.window) };
        note_as("borda", &format!("zona de largar destruída na borda {:?}: {}; {}", self.side, self.life.why(), buttons::state()));
    }
}
