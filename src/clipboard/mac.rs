//! A área de transferência geral do macOS, sem abrir outros programas.
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;

use crate::wire::frames::MAX_CLIPBOARD;

/// `None` se está vazia, não é texto ou é grande demais.
pub async fn read() -> Option<String> {
    autoreleasepool(|_| {
        // SAFETY: constante do sistema, sempre válida.
        let kind = unsafe { NSPasteboardTypeString };
        let text = NSPasteboard::generalPasteboard().stringForType(kind)?;
        // Mede-se antes de copiar.
        (text.length() <= MAX_CLIPBOARD).then(|| text.to_string()).filter(|text| !text.is_empty() && text.len() <= MAX_CLIPBOARD)
    })
}

pub async fn write(text: &str) {
    autoreleasepool(|_| {
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        // SAFETY: constante do sistema, sempre válida.
        board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    })
}

/// O vigia ainda não existe aqui.
pub async fn secret() -> bool {
    false
}
