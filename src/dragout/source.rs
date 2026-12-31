//! A origem do arrasto: uma janela nossa debaixo do cursor recebe o clique injetado, e é
//! desse clique que sai o `DoDragDrop` com os ficheiros (`CF_HDROP`, pelo objeto do próprio Shell).
//! Só cópia: os originais nunca se movem. Corre num fio com o OLE já ligado (`OleInitialize`).
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Foundation::HWND as ShellWindow;
use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
use windows::Win32::System::Ole::{DROPEFFECT_COPY, IDropSource};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{BHID_DataObject, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName};
use windows::core::PCWSTR;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::pointer::{self, Held};
use crate::appwindow::windows::buttons;

const NOTIFY: u32 = 0x100;
const STEPS: i32 = 30;

/// Os ficheiros como o Explorador os daria a arrastar.
pub(super) fn data_of(files: &[PathBuf]) -> windows::core::Result<IDataObject> {
    let mut lists: Vec<*const ITEMIDLIST> = vec![];
    let wide = |path: &Path| path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let parsed = files.iter().try_for_each(|file| {
        let (name, mut list) = (wide(file), std::ptr::null_mut());
        // SAFETY: `name` acaba em zero e vive durante a chamada; a lista liberta-se em baixo.
        unsafe { SHParseDisplayName(PCWSTR(name.as_ptr()), None::<&windows::Win32::System::Com::IBindCtx>, &mut list, 0, None) }?;
        lists.push(list);
        Ok::<(), windows::core::Error>(())
    });
    // SAFETY: as listas são as que o Shell acabou de dar.
    let data = parsed
        .and_then(|()| unsafe { SHCreateShellItemArrayFromIDLists(&lists)?.BindToHandler(None::<&windows::Win32::System::Com::IBindCtx>, &BHID_DataObject) });
    for list in lists {
        // SAFETY: cada uma liberta-se uma vez.
        unsafe { CoTaskMemFree(Some(list.cast())) };
    }
    data
}

/// O clique na nossa janela, no máximo 3 s.
pub(super) fn clicked(window: HWND) -> bool {
    // SAFETY: a janela é deste fio, que aqui atende as mensagens dele.
    unsafe {
        SetTimer(window, 1, 3000, None);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.hwnd == window && matches!(message.message, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
                KillTimer(window, 1);
                return true;
            }
            if message.hwnd == window && message.message == WM_TIMER {
                break;
            }
            DispatchMessageW(&message);
        }
    }
    false
}

/// Leva o cursor com o botão premido e larga-o, de um fio próprio: o do arrasto está preso no ciclo do OLE.
fn carry(from: (i32, i32), to: (i32, i32)) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        for step in 1..=STEPS {
            let at = |a: i32, b: i32| a + (b - a) * step / STEPS;
            pointer::move_to((at(from.0, to.0), at(from.1, to.1)));
            std::thread::sleep(Duration::from_millis(20));
        }
        // O destino precisa de ver o cursor parado em cima dele antes de o largar.
        for nudge in [1, 0, 1, 0] {
            pointer::move_to((to.0 + nudge, to.1));
            std::thread::sleep(Duration::from_millis(100));
        }
        pointer::release();
        for nudge in [1, 0] {
            std::thread::sleep(Duration::from_millis(100));
            pointer::move_to((to.0 + nudge, to.1));
        }
    })
}

/// Arrasta `files` de `from` até `to`. `Ok(true)`: quem estava em `to` disse que copiou.
pub fn drag(files: &[PathBuf], from: (i32, i32), to: (i32, i32), step: &mut dyn FnMut(&str)) -> Result<bool, String> {
    let data = data_of(files).map_err(|problem| format!("o Shell não deu os dados dos ficheiros: {problem}"))?;
    step("dados do arrasto (CF_HDROP) prontos");
    let window = own_window(from)?;
    let dropped = from_window(window, &data, from, to, step);
    // SAFETY: criada acima.
    unsafe { DestroyWindow(window) };
    dropped
}

/// A janela em `at`, pronta para o botão injetado; o arrasto acaba quando quem controla o largar.
pub fn offer(files: &[PathBuf], at: (i32, i32), ready: tokio::sync::oneshot::Sender<bool>) -> Result<(), String> {
    let data = data_of(files).map_err(|problem| format!("o Shell não deu os dados dos ficheiros: {problem}"))?;
    let window = own_window(at)?;
    // SAFETY: só uma pergunta.
    let ours = unsafe { WindowFromPoint(windows_sys::Win32::Foundation::POINT { x: at.0, y: at.1 }) } == window;
    super::live::publish(window as usize);
    let _ = ready.send(ours);
    // SAFETY: janela e objeto vivos até ao fim da chamada; só se permite copiar.
    let run = || unsafe { SHDoDragDrop(Some(ShellWindow(window)), &data, None::<&IDropSource>, DROPEFFECT_COPY) };
    let ended = (ours && clicked(window)).then(run).ok_or_else(|| buttons::missed(ours, at, pointer::position()));
    // SAFETY: criada acima.
    unsafe { DestroyWindow(window) };
    ended?.map(drop).map_err(|problem| problem.to_string())
}

pub(super) fn own_window(at: (i32, i32)) -> Result<HWND, String> {
    // SAFETY: a janela é deste fio e destrói-se por quem a pediu; os textos acabam em zero.
    let window = unsafe {
        let (none, menu, extra) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        let style = WS_POPUP | WS_VISIBLE | WS_BORDER | NOTIFY;
        let above = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        CreateWindowExW(above, w!("STATIC"), w!("Bindnet"), style, at.0 - 40, at.1 - 40, 80, 80, none, menu, extra, std::ptr::null())
    };
    if window.is_null() { Err("a janela própria não se criou".into()) } else { Ok(window) }
}

fn from_window(window: HWND, data: &IDataObject, from: (i32, i32), to: (i32, i32), step: &mut dyn FnMut(&str)) -> Result<bool, String> {
    if !pointer::move_to(from) {
        return Err("o sistema recusou o movimento injetado (ecrã bloqueado ou janela de administrador à frente)".into());
    }
    std::thread::sleep(Duration::from_millis(200));
    // Só se carrega em cima de nós: nunca no que a pessoa tiver aberto.
    let (x, y) = pointer::position();
    // SAFETY: só uma pergunta.
    if unsafe { WindowFromPoint(windows_sys::Win32::Foundation::POINT { x, y }) } != window {
        return Err("a janela própria não ficou debaixo do cursor: não se carrega em nada".into());
    }
    step("janela própria debaixo do cursor");
    let held = Held::press().ok_or("o sistema recusou o botão injetado")?;
    if !clicked(window) {
        return Err("o clique injetado não chegou à janela própria".into());
    }
    step("clique injetado recebido; começa o arrasto");
    let mover = carry(from, to);
    // SAFETY: janela e objeto vivos até ao fim da chamada; só se permite copiar.
    let ended = unsafe { SHDoDragDrop(Some(ShellWindow(window)), data, None::<&IDropSource>, DROPEFFECT_COPY) };
    let _ = mover.join();
    drop(held);
    let effect = ended.map_err(|problem| format!("o DoDragDrop falhou: {problem}"))?;
    step(&format!("o DoDragDrop acabou com o efeito {} (1 = copiado, 0 = recusado ou cancelado)", effect.0));
    Ok(effect == DROPEFFECT_COPY)
}
