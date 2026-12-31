//! A faixa como destino de arrasto: os caminhos vêm à entrada, para o arrasto poder atravessar ao
//! chegar ao extremo do ecrã. Só se copia. O fio é só da faixa: liga o OLE e desliga-o.
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize, OleUninitialize, RegisterDragDrop,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::core::{Ref, implement};
use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowTextW;

use super::screen::{entered, from_edge, paths};
use super::{Given, Zone, past};
use crate::wire::frames::Side;

#[derive(Default)]
struct State {
    paths: Vec<PathBuf>,
    given: Option<Given>,
    armed: bool,
    entered: bool,
    /// Só se apanha; o arrasto já saiu.
    take: bool,
    left: bool,
    /// Está dentro da janela agora.
    over: bool,
    /// O que o centro deixa: copiar, e levar o arrasto no extremo.
    accepts: bool,
    carries: bool,
}

mod registered;
pub use registered::Registered;

type Effect = *mut DROPEFFECT;
#[implement(IDropTarget)]
struct Target {
    state: Rc<RefCell<State>>,
    side: Side,
    window: windows_sys::Win32::Foundation::HWND,
    /// Os lados do retângulo da janela, em píxeis do ecrã.
    area: [i32; 4],
}
pub fn register(window: windows_sys::Win32::Foundation::HWND, zone: &Zone) -> Option<Registered> {
    let (window, mut rect) = (HWND(window), windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 });
    // SAFETY: `rect` é nosso e a janela existe.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(window.0, &mut rect) };
    let (state, area): (Rc<RefCell<State>>, _) = (Rc::default(), [rect.left, rect.top, rect.right, rect.bottom]);
    state.borrow_mut().take = zone.take;
    (state.borrow_mut().accepts, state.borrow_mut().carries) = (zone.accepts, zone.carries);
    let target: IDropTarget = Target { state: state.clone(), side: zone.side, window: window.0, area }.into();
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

impl Target_Impl {
    fn effect(&self) -> DROPEFFECT {
        // A apanhar também se mostra «copiar»: o proibido por cima da borda parecia uma recusa.
        let state = self.state.borrow();
        if state.accepts && !state.paths.is_empty() { DROPEFFECT_COPY } else { DROPEFFECT_NONE }
    }

    /// Responde ao sistema e, no extremo, dá o arrasto como levado.
    fn over(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: Effect) {
        // SAFETY: o sistema dá um sítio válido para a resposta.
        unsafe { *effect = self.effect() };
        let mut state = self.state.borrow_mut();
        // Só o botão principal: um arrasto com o direito nunca atravessa.
        let past = past(&mut state.armed, from_edge(self.side, self.area, at)) && keys.0 & MK_LBUTTON.0 != 0;
        if past && state.carries && !state.paths.is_empty() {
            state.given = Some(Given::Carry(std::mem::take(&mut state.paths)));
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<'_, IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: Effect) -> windows::core::Result<()> {
        // Saiu e voltou a entrar: a saída anterior já não conta.
        self.state.borrow_mut().left = false;
        self.state.borrow_mut().entered = true;
        self.state.borrow_mut().over = true;
        self.state.borrow_mut().paths = data.as_ref().map(paths).unwrap_or_default();
        entered(self.state.borrow().paths.len());
        if self.state.borrow().accepts && self.state.borrow().paths.is_empty() {
            // O sistema mostra o sinal de proibido: a faixa diz porquê.
            // SAFETY: a janela é deste fio e o texto acaba em zero.
            unsafe { SetWindowTextW(self.window, windows_sys::w!("Só se enviam ficheiros e pastas guardados neste computador")) };
        }
        self.over(keys, at, effect);
        Ok(())
    }

    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: Effect) -> windows::core::Result<()> {
        self.over(keys, at, effect);
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        let mut state = self.state.borrow_mut();
        state.over = false;
        if state.take {
            state.left = true;
        } else {
            state.paths.clear();
        }
        Ok(())
    }

    fn Drop(&self, _data: Ref<'_, IDataObject>, _keys: MODIFIERKEYS_FLAGS, _at: &POINTL, effect: Effect) -> windows::core::Result<()> {
        // A apanhar nunca se aceita o largar: a origem não copia nem move nada.
        let said = if self.state.borrow().take { DROPEFFECT_NONE } else { self.effect() };
        // SAFETY: como em `over`.
        unsafe { *effect = said };
        let mut state = self.state.borrow_mut();
        let paths = std::mem::take(&mut state.paths);
        let paths = if state.take { vec![] } else { paths };
        state.over = false;
        state.given = (state.accepts && !paths.is_empty()).then_some(Given::Drop(paths));
        Ok(())
    }
}
