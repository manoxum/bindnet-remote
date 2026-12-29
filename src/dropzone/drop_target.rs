//! A faixa como destino de arrasto: os caminhos vêm à entrada, para o arrasto poder atravessar ao
//! chegar ao extremo do ecrã. Só se copia. O fio é só da faixa: liga o OLE e desliga-o.
use std::cell::RefCell;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize, OleUninitialize, RegisterDragDrop, ReleaseStgMedium,
    RevokeDragDrop,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::{Ref, implement};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};

use super::{Given, Zone, past};
use crate::wire::frames::Side;

#[derive(Default)]
struct State {
    paths: Vec<PathBuf>,
    given: Option<Given>,
    armed: bool,
}

type Effect = *mut DROPEFFECT;
#[implement(IDropTarget)]
struct Target {
    state: Rc<RefCell<State>>,
    accepts: bool,
    carries: bool,
    side: Side,
    /// Os lados do retângulo da janela, em píxeis do ecrã.
    area: [i32; 4],
}
pub struct Registered {
    window: HWND,
    state: Rc<RefCell<State>>,
    _target: IDropTarget,
}
impl Registered {
    pub fn take(&self) -> Option<Given> {
        self.state.borrow_mut().given.take()
    }
}
impl Drop for Registered {
    fn drop(&mut self) {
        // SAFETY: registada neste fio, que ligou o OLE.
        unsafe {
            let _ = RevokeDragDrop(self.window);
            OleUninitialize();
        }
    }
}

pub fn register(window: windows_sys::Win32::Foundation::HWND, zone: &Zone) -> Option<Registered> {
    let (window, mut rect) = (HWND(window), windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 });
    // SAFETY: `rect` é nosso e a janela existe.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(window.0, &mut rect) };
    let (state, area): (Rc<RefCell<State>>, _) = (Rc::default(), [rect.left, rect.top, rect.right, rect.bottom]);
    let (accepts, carries, side) = (zone.accepts, zone.carries, zone.side);
    let target: IDropTarget = Target { state: state.clone(), accepts, carries, side, area }.into();
    // SAFETY: a janela é deste fio; o registo desfaz-se ao largar o valor.
    unsafe {
        OleInitialize(None).ok()?;
        if RegisterDragDrop(window, &target).is_err() {
            OleUninitialize();
            return None;
        }
    }
    Some(Registered { window, state, _target: target })
}

/// Píxeis até ao extremo do ecrã virtual do lado da faixa; a barra de tarefas não conta.
fn from_edge(side: Side, area: [i32; 4], at: &POINTL) -> i32 {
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

fn paths(data: &IDataObject) -> Vec<PathBuf> {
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
impl Target_Impl {
    fn effect(&self) -> DROPEFFECT {
        if self.accepts && !self.state.borrow().paths.is_empty() { DROPEFFECT_COPY } else { DROPEFFECT_NONE }
    }

    /// Responde ao sistema e, no extremo, dá o arrasto como levado.
    fn over(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: Effect) {
        // SAFETY: o sistema dá um sítio válido para a resposta.
        unsafe { *effect = self.effect() };
        let mut state = self.state.borrow_mut();
        // Só o botão principal: um arrasto com o direito nunca atravessa.
        let past = past(&mut state.armed, from_edge(self.side, self.area, at)) && keys.0 & MK_LBUTTON.0 != 0;
        if past && self.carries && !state.paths.is_empty() {
            state.given = Some(Given::Carry(std::mem::take(&mut state.paths)));
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<'_, IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: Effect) -> windows::core::Result<()> {
        self.state.borrow_mut().paths = data.as_ref().map(paths).unwrap_or_default();
        self.over(keys, at, effect);
        Ok(())
    }

    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: Effect) -> windows::core::Result<()> {
        self.over(keys, at, effect);
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        self.state.borrow_mut().paths.clear();
        Ok(())
    }

    fn Drop(&self, _data: Ref<'_, IDataObject>, _keys: MODIFIERKEYS_FLAGS, _at: &POINTL, effect: Effect) -> windows::core::Result<()> {
        // SAFETY: como em `over`.
        unsafe { *effect = self.effect() };
        let mut state = self.state.borrow_mut();
        let paths = std::mem::take(&mut state.paths);
        state.given = (self.accepts && !paths.is_empty()).then_some(Given::Drop(paths));
        Ok(())
    }
}
