//! O fio da imagem: descodifica tudo o que chega, por ordem, e mostra só a mais recente.
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use anyhow::Result;
use windows::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
use windows_sys::w;

use decode::{Decoder, Frame};
use present::Presenter;

use super::link::Link;
use crate::screen::win::device::{self, Runtime};

pub mod decode;
mod dock;
mod flow;
mod form;
mod handle;
pub mod place;
mod present;

/// Uma fila de dois segundos quer dizer que este computador não acompanha.
const LATE: usize = 120;
/// De quanto em quanto se olha para o resto sem nada a chegar.
const LOOK: Duration = Duration::from_millis(100);

/// O que a leitura entrega: se começa aqui uma imagem inteira, o instante e a unidade H.264.
pub struct Unit {
    pub key: bool,
    pub micros: u64,
    pub data: Vec<u8>,
}

/// O que a janela quer saber deste fio.
#[derive(Clone, Copy, PartialEq)]
pub enum Sight {
    /// Com a largura e a altura da imagem.
    Arrived(u32, u32),
    Stopped,
}

/// O tamanho do monitor e a parte de baixo que a doca ocupa, mudados pela janela e lidos aqui.
#[derive(Clone)]
pub struct Size(Arc<AtomicU64>, Arc<AtomicU32>);

impl Size {
    pub fn new(size: (u32, u32)) -> Size {
        let shared = Size(Arc::default(), Arc::default());
        shared.set(size);
        shared
    }

    pub fn set(&self, (width, height): (u32, u32)) {
        self.0.store(u64::from(width) << 32 | u64::from(height), Ordering::Relaxed);
    }

    pub fn get(&self) -> (u32, u32) {
        let both = self.0.load(Ordering::Relaxed);
        ((both >> 32) as u32, both as u32)
    }

    /// A imagem encolhe para dar lugar à doca, em vez de ficar por baixo dela.
    pub fn keep(&self, height: u32) {
        self.1.store(height, Ordering::Relaxed);
    }

    pub fn kept(&self) -> u32 {
        self.1.load(Ordering::Relaxed)
    }

    /// O que sobra para a imagem.
    pub fn free(&self) -> (u32, u32) {
        let (width, height) = self.get();
        (width, height.saturating_sub(self.kept()).max(1))
    }
}

struct Picture {
    decoder: Decoder,
    presenter: Presenter,
}

impl Picture {
    fn open(window: HWND, size: (u32, u32)) -> Result<Picture> {
        let (card, context) = device::create()?;
        Ok(Picture { decoder: Decoder::open(&card)?, presenter: Presenter::new(&card, &context, window, size)? })
    }

    /// Larga a janela de verdade: a placa adia-o até ao próximo trabalho que lhe dão.
    fn release(self) {
        let card = self.presenter.device().clone();
        drop(self);
        // SAFETY: o contexto é o deste dispositivo, e já ninguém desenha.
        unsafe {
            if let Ok(context) = card.GetImmediateContext() {
                context.ClearState();
                context.Flush();
            }
        }
    }
}

/// Prioridade de jogo para este fio, como o Windows dá a quem desenha em ecrã inteiro.
fn hurry() {
    let mut task = 0;
    // SAFETY: nome fixo e um número de saída local; dura até o fio acabar.
    if unsafe { AvSetMmThreadCharacteristicsW(w!("Games"), &mut task) }.is_null() {
        eprintln!("visor: o Windows não deu prioridade de jogo à imagem");
    }
}

/// Corre até a leitura acabar. `ready` diz se a placa aceitou, antes de se gastar o endereço.
pub fn run(window: isize, room: &Size, units: Receiver<Unit>, link: Receiver<Link>, ready: impl FnOnce(Result<()>), tell: impl Fn(Sight)) {
    hurry();
    let opened = Runtime::start().and_then(|runtime| Ok((Picture::open(HWND(window as *mut _), room.get())?, runtime)));
    let (picture, _runtime) = match opened {
        Ok(opened) => opened,
        Err(problem) => return ready(Err(problem)),
    };
    ready(Ok(()));
    let Ok(link) = link.recv() else { return };
    let mut show = flow::Flow::new(picture, window, room.clone(), link, tell);
    let mut queue = VecDeque::new();
    loop {
        match units.recv_timeout(LOOK) {
            Ok(unit) => queue.push_back(unit),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        queue.extend(units.try_iter());
        show.follow_size();
        if queue.len() > LATE {
            show.fall_behind();
            queue.clear();
        }
        let mut newest: Option<Frame> = None;
        for unit in queue.drain(..) {
            newest = show.decode(&unit).or(newest);
        }
        match newest {
            Some(frame) => show.present(frame),
            None => show.ask_if_waiting(),
        }
    }
}
