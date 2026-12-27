//! Pede ao macOS que não adormeça nem atrase este programa enquanto controla ou é controlado
//! (App Nap): sem janelas à vista, os temporizadores dele passavam a acordar tarde.
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

/// Vale até ser largado. O computador continua a poder adormecer por falta de uso.
pub struct Awake(Retained<ProtocolObject<dyn NSObjectProtocol>>);

// SAFETY: só se guarda para devolver ao NSProcessInfo, que se pode usar de qualquer fio.
unsafe impl Send for Awake {}

impl Awake {
    pub fn hold() -> Awake {
        let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical;
        Awake(NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &NSString::from_str("Controle remoto do Bindnet")))
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: é o objeto devolvido por `beginActivity`, terminado uma só vez.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) }
    }
}
