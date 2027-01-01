//! O fio que lê o que o agente manda e o entrega a quem o trata: imagem, som ou janela.
use std::net::TcpStream;
use std::sync::mpsc::{Sender, SyncSender};

use tokio_tungstenite::tungstenite::{Message, WebSocket};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use super::image::Unit;
use crate::wire::frames::{AUDIO, VIDEO};

/// Algo para a janela tratar, no endereço que a mensagem leva; e o fim da conversa.
pub const TOLD: u32 = WM_APP;
pub const GONE: u32 = WM_APP + 1;
/// Pacotes de 5 ms à espera da placa de som; o que não couber perde-se em vez de atrasar.
pub const SOUNDS: usize = 32;

pub type Told = Box<(u8, Vec<u8>)>;

pub fn run(mut from: WebSocket<TcpStream>, window: isize, units: &Sender<Unit>, sounds: &SyncSender<Vec<u8>>) {
    while let Ok(message) = from.read() {
        let Message::Binary(data) = message else { continue };
        let Some((&kind, rest)) = data.split_first() else { continue };
        match kind {
            VIDEO => {
                let Some(unit) = unit(rest) else { continue };
                if units.send(unit).is_err() {
                    break;
                }
            }
            AUDIO => drop(sounds.try_send(rest.to_vec())),
            _ => {
                let told = Box::into_raw(Box::new((kind, rest.to_vec())));
                // SAFETY: quem recebe a mensagem fica dono do que ela leva; se não couber, volta a ser nosso.
                unsafe {
                    if PostMessageW(window as HWND, TOLD, 0, told as isize) == 0 {
                        drop(Box::from_raw(told));
                    }
                }
            }
        }
    }
    // SAFETY: só põe uma mensagem na fila.
    unsafe { PostMessageW(window as HWND, GONE, 0, 0) };
}

/// Bandeira (1: começa aqui), instante (`u64`) e a imagem.
pub fn unit(data: &[u8]) -> Option<Unit> {
    let (head, body) = data.split_at_checked(9)?;
    let micros = u64::from_be_bytes(head[1..].try_into().ok()?);
    (!body.is_empty()).then(|| Unit { key: head[0] & 1 == 1, micros, data: body.to_vec() })
}

/// O que `TOLD` leva; só se chama uma vez por mensagem.
pub fn take(told: isize) -> Told {
    // SAFETY: o endereço foi dado por `run` com `Box::into_raw` e a mensagem só chega uma vez.
    unsafe { Box::from_raw(told as *mut (u8, Vec<u8>)) }
}
