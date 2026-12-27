//! O que passa pelo rato e pelo teclado verdadeiros, num fio próprio: o macOS chama-nos a
//! cada evento e espera pela resposta, que é deixá-lo seguir ou ficar com ele.
use std::cell::RefCell;
use std::ptr::{NonNull, null_mut};
use std::sync::{Arc, Mutex};

use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes, kCFRunLoopDefaultMode};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType};

use super::watch::Watch;
use super::{events::MARK, permit};
use crate::input::Input;

const WANTED: [CGEventType; 14] = [
    CGEventType::MouseMoved,
    CGEventType::LeftMouseDown,
    CGEventType::LeftMouseUp,
    CGEventType::LeftMouseDragged,
    CGEventType::RightMouseDown,
    CGEventType::RightMouseUp,
    CGEventType::RightMouseDragged,
    CGEventType::OtherMouseDown,
    CGEventType::OtherMouseUp,
    CGEventType::OtherMouseDragged,
    CGEventType::ScrollWheel,
    CGEventType::KeyDown,
    CGEventType::KeyUp,
    CGEventType::FlagsChanged,
];

struct Here {
    port: CFRetained<CFMachPort>,
    watch: Arc<Mutex<Watch>>,
}

thread_local! {
    /// Só existe no fio da captura, que é também onde o sistema nos chama.
    static HERE: RefCell<Option<Here>> = const { RefCell::new(None) };
}

/// Corre até a autorização ser retirada; `false` se o sistema nem deixou começar. Com a
/// autorização retirada, um gancho destes por fechar deixava o Mac sem rato nem teclado.
pub fn run(watch: Arc<Mutex<Watch>>) -> bool {
    let mask = WANTED.iter().fold(0, |mask, kind| mask | 1 << kind.0);
    // SAFETY: `on_event` tem a forma pedida e não usa o ponteiro de contexto.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            mask,
            Some(on_event),
            null_mut(),
        )
    };
    let (Some(port), Some(here)) = (port, CFRunLoop::current()) else { return false };
    let Some(source) = CFMachPort::new_run_loop_source(None, Some(&port), 0) else { return false };
    // SAFETY: constantes do sistema, sempre válidas.
    let (common, default) = unsafe { (kCFRunLoopCommonModes, kCFRunLoopDefaultMode) };
    here.add_source(Some(&source), common);
    HERE.set(Some(Here { port: port.clone(), watch }));
    while permit::accessibility() {
        CFRunLoop::run_in_mode(default, 1.0, false);
    }
    CGEvent::tap_enable(&port, false);
    port.invalidate();
    HERE.set(None);
    true
}

unsafe extern "C-unwind" fn on_event(_: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, _: *mut std::ffi::c_void) -> *mut CGEvent {
    let pass = event.as_ptr();
    let kept = HERE.with_borrow(|here| {
        let Some(here) = here else { return false };
        if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
            CGEvent::tap_enable(&here.port, true);
            return false;
        }
        // SAFETY: o sistema dá um evento válido durante esta chamada.
        let event = unsafe { event.as_ref() };
        // O que outro nó injeta aqui não volta a sair.
        CGEvent::integer_value_field(Some(event), CGEventField::EventSourceUserData) != MARK && here.watch.lock().unwrap().take(kind, event)
    });
    if kept { null_mut() } else { pass }
}

/// Diz a quem pediu a captura que o sistema a recusou.
pub fn refused(watch: &Mutex<Watch>) {
    let _ = watch.lock().unwrap().inputs.send(Input::Problem("O macOS não deixou captar o rato e o teclado.".into()));
}
