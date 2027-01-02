//! A janela em si: cobre o monitor, junta os fios da imagem e do som e atende o que o agente diz.
use std::cell::RefCell;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::frame::{attend, attend_all, create, pump};
use super::image::{self, Sight};
use super::input::Input;
use super::link::{Link, Target};
use super::notes::Notes;
use super::reading::{self, GONE, TOLD};
use super::{pin::Pin, sound};
use crate::wire::{frames::UAC_REPLY, pane};

/// A imagem chegou (com o tamanho dela) ou parou.
const SEEN: u32 = WM_APP + 2;
const STOPPED: u32 = WM_APP + 3;
/// O pedido do protetor de ecrã, que a biblioteca não traz.
const SC_SCREENSAVE: u32 = 0xf140;
/// O que um fio tem para acabar sozinho depois de a conversa fechar.
const FAREWELL: Duration = Duration::from_secs(2);

pub struct State {
    pub link: Link,
    pub input: Input,
    pub notes: Notes,
    pub pin: Pin,
}

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

pub fn run(target: Target) -> Result<()> {
    // SAFETY: antes de haver janelas; o pedido de manter o ecrã aceso acaba com o processo.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED);
    }
    let pin = Pin::new(&target.monitor).context("o monitor escolhido não existe")?;
    let window = create(&target.title, &pin, Some(proc))?;
    let (units, to_show) = channel();
    let (links, link_ready) = channel();
    let (answer, ready) = channel();
    let (handle, room) = (window as isize, pin.room());
    let tell = move |sight| {
        let (message, first, second) = match sight {
            Sight::Arrived(width, height) => (SEEN, width as usize, height as isize),
            Sight::Stopped => (STOPPED, 0, 0),
        };
        // SAFETY: só põe uma mensagem na fila; com a janela fechada não faz nada.
        unsafe { PostMessageW(handle as HWND, message, first, second) };
    };
    let shown = std::thread::Builder::new()
        .name("imagem".into())
        .spawn(move || image::run(handle, &room, to_show, link_ready, |done| drop(answer.send(done)), tell))?;
    // A placa primeiro: se não servir, o endereço ainda vale para o navegador.
    attend(&ready).context("o fio da imagem acabou")??;
    let (link, read) = Link::connect(&target, pin.size())?;
    let (packets, to_play) = std::sync::mpsc::sync_channel(reading::SOUNDS);
    let heard = std::thread::Builder::new().name("som".into()).spawn(move || sound::run(to_play))?;
    links.send(link.clone()).ok().context("o fio da imagem acabou")?;
    STATE.set(Some(State {
        link: link.clone(),
        input: Input::new(link.clone(), pin.room()),
        notes: Notes::new(window, &target.title, pin.area(), pin.room()),
        pin,
    }));
    std::thread::Builder::new().name("leitura".into()).spawn(move || reading::run(read, handle, &units, &packets))?;
    // Fora do estado: o foco chega logo, por uma mensagem que também o usa.
    if let Some(pin) = with(|state| state.pin.clone()) {
        pin.place(window);
    }
    link.send(UAC_REPLY, &pane::ready(&std::env::var(pane::WINDOW_KEY).unwrap_or_default()));
    link.view(None);
    attend_all();
    link.close();
    STATE.take();
    let until = Instant::now() + FAREWELL;
    while !(shown.is_finished() && heard.is_finished()) && Instant::now() < until {
        pump();
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

fn with<T>(change: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|state| {
        // Uma mensagem que chega enquanto se trata outra segue pelo caminho normal do sistema.
        state.try_borrow_mut().ok()?.as_mut().map(change)
    })
}

unsafe extern "system" fn proc(window: HWND, message: u32, first: WPARAM, second: LPARAM) -> LRESULT {
    let done = match message {
        WM_CLOSE | GONE => {
            // SAFETY: acaba o ciclo deste fio.
            unsafe { PostQuitMessage(0) };
            return 0;
        }
        TOLD => {
            let told = reading::take(second);
            with(|state| state.notes.told(*told, &mut state.input, &state.link));
            return 0;
        }
        SEEN => {
            with(|state| {
                state.input.image = (first as u32, second as u32);
                state.notes.seen();
            });
            return 0;
        }
        STOPPED => {
            with(|state| state.notes.stopped());
            return 0;
        }
        _ if with(|state| state.notes.hear(message, first, second, &mut state.input, &state.link)) == Some(true) => return 0,
        WM_TIMER if Pin::owns(first) => {
            if let Some(pin) = with(|state| state.pin.settle(window).then(|| state.pin.clone())).flatten() {
                pin.place(window);
                with(|state| state.notes.cover(pin.area()));
            }
            return 0;
        }
        WM_TIMER => {
            with(|state| state.notes.timer(first, &state.link));
            return 0;
        }
        WM_DISPLAYCHANGE => with(|state| state.pin.changed(window)).and(None),
        // Nem o protetor de ecrã nem o menu da janela: as teclas são do outro computador.
        WM_SYSCOMMAND if [SC_KEYMENU, SC_SCREENSAVE, SC_MONITORPOWER].contains(&(first as u32 & 0xfff0)) => return 0,
        WM_MOUSEMOVE => with(|state| {
            state.notes.touch(second, state.input.dragging());
            state.input.take(window, message, first, second)
        })
        .flatten(),
        _ => with(|state| state.input.take(window, message, first, second)).flatten(),
    };
    // SAFETY: o que não é nosso segue para o sistema.
    done.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, first, second) })
}
