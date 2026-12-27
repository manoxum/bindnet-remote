//! As duas autorizações que a pessoa dá nas Definições do Sistema. Só se perguntam e se
//! explicam: quem decide é ela, e sem elas não se faz nada.
use std::sync::atomic::{AtomicBool, Ordering};

use objc2_application_services::{AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};

pub const NO_ACCESSIBILITY: &str =
    "falta a autorização «Acessibilidade». Neste Mac, abra Definições do Sistema → Privacidade e Segurança → Acessibilidade e ligue o Bindnet";
pub const NO_SCREEN: &str = "Falta a autorização «Gravação do ecrã». Nesse Mac, abra Definições do Sistema → Privacidade e Segurança → Gravação do ecrã, ligue o Bindnet e volte a abri-lo.";

/// Usar e captar o rato e o teclado.
pub fn accessibility() -> bool {
    // SAFETY: só pergunta ao sistema.
    unsafe { AXIsProcessTrusted() }
}

/// Ver o ecrã e ouvir o som do sistema.
pub fn screen() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// O aviso do próprio macOS, com o atalho para as Definições. Uma vez por arranque: a
/// resposta não chega por aqui, e repeti-lo só incomodava.
pub fn ask_accessibility() {
    static ASKED: AtomicBool = AtomicBool::new(false);
    if !ASKED.swap(true, Ordering::Relaxed) {
        // SAFETY: a chave é a que o sistema define e o valor um booleano, como ele pede.
        unsafe {
            let options = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
            AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
        }
    }
}

static ASKED_SCREEN: AtomicBool = AtomicBool::new(false);

pub fn ask_screen() {
    if !ASKED_SCREEN.swap(true, Ordering::Relaxed) {
        CGRequestScreenCaptureAccess();
    }
}

pub fn asked_screen() -> bool {
    ASKED_SCREEN.load(Ordering::Relaxed)
}
