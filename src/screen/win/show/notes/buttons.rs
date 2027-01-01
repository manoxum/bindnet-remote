//! Os botões de cada aviso: onde estão, o que dizem e o que fazem.
use windows_sys::Win32::Foundation::{HWND, RECT};

use super::card::Kind;
use super::paint::{DARK, WHITE, scale};

const RED: u32 = 0x4d48e5;
const FAINT: u32 = 0x3b3533;

#[derive(Clone, Copy, PartialEq)]
pub enum Press {
    End,
    Refuse,
}

pub struct Button {
    pub place: RECT,
    pub label: &'static str,
    pub back: u32,
    pub ink: u32,
    pub ready: bool,
    pub press: Press,
}

pub fn buttons(window: HWND, room: RECT, kind: &Kind) -> Vec<Button> {
    let unit = scale(window);
    let middle = room.right / 2;
    let side = |left: i32, right: i32| RECT { left: room.right - unit(left), top: unit(20), right: room.right - unit(right), bottom: room.bottom - unit(20) };
    let end = |place, label, back, ink| Button { place, label, back, ink, ready: true, press: Press::End };
    match kind {
        Kind::Bar(_) => vec![],
        Kind::Countdown(_) => {
            let place = RECT { left: middle - unit(95), top: room.bottom - unit(78), right: middle + unit(95), bottom: room.bottom - unit(30) };
            vec![end(place, "Encerrar agora", WHITE, DARK)]
        }
        Kind::Wall(wall) => {
            let mut all = vec![end(side(166, 16), "Encerrar projeção", FAINT, WHITE)];
            if wall.refusable {
                all.push(Button {
                    place: side(310, 176),
                    label: "Abortar pedido",
                    back: if wall.ready { RED } else { FAINT },
                    ink: WHITE,
                    ready: wall.ready,
                    press: Press::Refuse,
                });
            }
            all
        }
    }
}
