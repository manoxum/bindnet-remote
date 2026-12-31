//! O registo de uma faixa como destino, e o que a janela dela lhe pergunta a cada passo.
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Ole::{IDropTarget, OleUninitialize, RevokeDragDrop};

use super::{Given, State};

pub struct Registered {
    pub(super) window: HWND,
    pub(super) state: Rc<RefCell<State>>,
    pub(super) _target: IDropTarget,
}
impl Registered {
    pub fn take(&self) -> Option<Given> {
        self.state.borrow_mut().given.take()
    }
    pub fn has_paths(&self) -> bool {
        !self.state.borrow().paths.is_empty()
    }
    pub fn gone(&self) -> Option<Vec<PathBuf>> {
        let mut state = self.state.borrow_mut();
        (state.left && !state.paths.is_empty()).then(|| std::mem::take(&mut state.paths))
    }
    /// O arrasto chegou ao extremo na faixa da porta: daqui em diante só se apanha.
    pub fn begin_take(&self) {
        self.state.borrow_mut().take = true;
    }
    pub fn entered(&self) -> bool {
        self.state.borrow().entered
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
