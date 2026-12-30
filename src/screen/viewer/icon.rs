//! O ícone do visor na barra de tarefas. No Linux quem o põe é o próprio visor, com o que lhe chega;
//! no Windows a janela é do navegador, e o agente dá-lhe o ícone e uma identidade própria.
use crate::preview::Preview;

#[cfg(any(test, not(windows)))]
pub fn set_icon(_name: &str, _node: &str, _icon: &Preview) {}

#[cfg(all(windows, not(test)))]
pub use windows::set_icon;

#[cfg(all(windows, not(test)))]
mod windows {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    use std::time::Duration;

    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    use windows::core::GUID;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICON_BIG, ICON_SMALL, ICONINFO, SendNotifyMessageW, WM_SETICON};

    use super::super::place::find_window;
    use super::Preview;

    /// `System.AppUserModel.ID`.
    const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
    /// Os ícones já criados, pelos píxeis: a janela usa-os enquanto viver, não se destroem.
    static MADE: LazyLock<Mutex<HashMap<Vec<u8>, isize>>> = LazyLock::new(Mutex::default);

    pub fn set_icon(name: &str, node: &str, icon: &Preview) {
        let title = format!("{}{name}", crate::appwindow::protocol::VIEWER_MARK);
        let (identity, icon) = (format!("Bindnet.Visor.{node}"), icon.clone());
        std::thread::spawn(move || {
            // A página leva um instante a mudar o título.
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(100));
                if let Some(window) = find_window(&title) {
                    return apply(window, &identity, &icon);
                }
            }
            eprintln!("não se encontrou o visor para lhe pôr o ícone");
        });
    }

    fn apply(window: HWND, identity: &str, icon: &Preview) {
        // SAFETY: a janela acabou de ser encontrada; se já fechou, as chamadas só dão erro.
        unsafe {
            let store = SHGetPropertyStoreForWindow::<IPropertyStore>(windows::Win32::Foundation::HWND(window));
            if store.and_then(|store| store.SetValue(&APP_ID, &PROPVARIANT::from(identity)).and_then(|()| store.Commit())).is_err() {
                eprintln!("o visor ficou agrupado com o navegador na barra de tarefas");
            }
        }
        let Some(handle) = made(icon) else { return };
        for size in [ICON_SMALL, ICON_BIG] {
            // SAFETY: não espera pela janela; o ícone fica vivo em `MADE`.
            unsafe { SendNotifyMessageW(window, WM_SETICON, size as usize, handle) };
        }
    }

    fn made(icon: &Preview) -> Option<isize> {
        let mut made = MADE.lock().ok()?;
        if let Some(handle) = made.get(&icon.rgba) {
            return Some(*handle);
        }
        let mut bgra = icon.rgba.clone();
        bgra.chunks_mut(4).for_each(|pixel| pixel.swap(0, 2));
        let (width, height) = (i32::from(icon.width), i32::from(icon.height));
        let empty = vec![0u8; bgra.len() / 32 + bgra.len() / 4];
        // SAFETY: os píxeis têm o tamanho dito; o `CreateIconIndirect` copia os bitmaps.
        let handle = unsafe {
            let color = CreateBitmap(width, height, 1, 32, bgra.as_ptr().cast());
            let mask = CreateBitmap(width, height, 1, 1, empty.as_ptr().cast());
            let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            let handle = CreateIconIndirect(&info);
            DeleteObject(color);
            DeleteObject(mask);
            handle
        };
        (!handle.is_null()).then(|| *made.entry(icon.rgba.clone()).or_insert(handle as isize))
    }
}
