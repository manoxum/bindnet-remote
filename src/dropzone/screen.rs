//! O que a faixa do Windows sabe do ecrã e da última que abriu.
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use windows::Win32::Foundation::POINTL;
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{CF_HDROP, ReleaseStgMedium};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WM_LBUTTONUP, WM_RBUTTONUP,
};

use super::Zone;
use crate::appwindow::windows::buttons;
use crate::wire::frames::Side;

/// Quando fechou a última faixa em que nada entrou.
static UNUSED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn unused() -> MutexGuard<'static, Option<Instant>> {
    UNUSED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Píxeis até ao extremo do ecrã virtual do lado da faixa; a barra de tarefas não conta.
pub fn from_edge(side: Side, area: [i32; 4], at: &POINTL) -> i32 {
    // SAFETY: só perguntas.
    let (left, top, width, height) = unsafe {
        (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))
    };
    match side {
        Side::Left => at.x - area[0].max(left),
        Side::Right => area[2].min(left + width) - 1 - at.x,
        Side::Top => at.y - area[1].max(top),
        Side::Bottom => area[3].min(top + height) - 1 - at.y,
    }
}

/// A faixa junto à borda do monitor onde está o cursor.
pub fn place(side: Side) -> RECT {
    let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut at = POINT { x: 0, y: 0 };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, rcMonitor: empty, rcWork: empty, dwFlags: 0 };
    // SAFETY: o que se escreve é nosso, com o tamanho dito.
    unsafe {
        GetCursorPos(&mut at);
        GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info);
    }
    let mut area = info.rcWork;
    match side {
        Side::Left => area.right = area.left + 160,
        Side::Right => area.left = area.right - 160,
        Side::Top => area.bottom = area.top + 72,
        Side::Bottom => area.top = area.bottom - 72,
    }
    area
}

/// O cartão: junto à borda, com margem, à altura do ponteiro.
pub fn beside(side: Side) -> RECT {
    let band = place(side);
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe { GetCursorPos(&mut at) };
    let (width, height, margin) = (260, 130, 8);
    let y = (at.y - height / 2).clamp(band.top, (band.bottom - height).max(band.top));
    let x = (at.x - width / 2).clamp(band.left, (band.right - width).max(band.left));
    let (left, top) = match side {
        Side::Left => (band.left + margin, y),
        Side::Right => (band.right - width - margin, y),
        Side::Top => (x, band.top + margin),
        Side::Bottom => (x, band.bottom - height - margin),
    };
    RECT { left, top, right: left + width, bottom: top + height }
}

pub use crate::appwindow::windows::buttons::{any_down as button_down, primary_down};

/// A mensagem do gancho é o largar do botão principal (o gancho vê o botão físico).
pub fn primary_up(message: u32) -> bool {
    // SAFETY: só uma pergunta.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    message == if swapped { WM_RBUTTONUP } else { WM_LBUTTONUP }
}

/// Porque é que o arrasto não se apanhou; sem nomes, e fora dos ganchos.
pub fn report(entered: bool, cancelled: bool, released: bool, away: bool) {
    let why = match () {
        _ if !entered => "nenhum arrasto entrou na faixa (não era de ficheiros, ou o programa corre como administrador)",
        _ if !cancelled => "o arrasto entrou sem ficheiros no disco (ZIP, telefone, anexo)",
        _ if released => "o botão subiu antes de o arrasto sair da faixa",
        _ if away => "o ponteiro saiu da faixa e o arrasto não se deu por cancelado",
        _ => "o Escape não cancelou o arrasto",
    };
    crate::appwindow::log::note_as("atravessar ficheiros", &format!("{why}; {}", buttons::state()));
}

/// A faixa que cobre a borda ficou sem arrasto nenhum lá dentro: fecha-se, e diz-se porquê.
pub fn empty_strip(strip: HWND, zone: &Zone, entered: bool, ticks: &mut u32) -> bool {
    *ticks += 1;
    // Parado no extremo, o programa que arrasta pode não voltar a ver o que está por baixo.
    if zone.take && !entered && (*ticks).is_multiple_of(5) {
        super::inject::nudge(zone.side);
    }
    let empty = crate::input::edge::door::abandoned(zone.take, entered, *ticks, crate::appwindow::windows::portal::files());
    if *ticks == 1 {
        buttons::strip_opened(strip);
    }
    (*ticks == 1 || empty).then(under);
    if empty {
        crate::appwindow::log::note_as("borda", "faixa fechada sem arrasto lá dentro (botão dado como premido?): o rato volta a passar");
    }
    empty
}

/// Para se provar porque o arrasto não entrou: o que estava debaixo do ponteiro e quem está acima.
fn under() {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` é nosso.
    unsafe { GetCursorPos(&mut at) };
    let (found, level, rat) = (buttons::describe((at.x, at.y)), crate::input::elevation(), buttons::state());
    crate::appwindow::log::note_as("borda", &format!("debaixo do ponteiro: {found}; {level}; {rat}"));
}

/// Um arrasto chegou à faixa.
pub fn entered(files: usize) {
    crate::appwindow::log::note_as("borda", &format!("o arrasto entrou na faixa, com {files} ficheiros no disco; {}", buttons::state()));
}

/// Os ficheiros que o arrasto traz.
pub fn paths(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let mut all = vec![];
    // SAFETY: o meio é um HDROP (pedido assim), lê-se com os tamanhos ditos e liberta-se.
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else { return all };
        let drop = HDROP(medium.u.hGlobal.0);
        for index in 0..DragQueryFileW(drop, u32::MAX, None) {
            let mut name = vec![0u16; DragQueryFileW(drop, index, None) as usize + 1];
            let length = DragQueryFileW(drop, index, Some(&mut name)) as usize;
            all.push(PathBuf::from(OsString::from_wide(&name[..length])));
        }
        ReleaseStgMedium(&mut medium);
    }
    all
}
