//! A pasta por baixo do ponteiro no Windows: o ambiente de trabalho ou uma janela do Explorador e,
//! numa delas, a subpasta apontada. Sem nenhuma, Transferências.
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IServiceProvider};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, IFolderView, IPersistFolder2, IShellBrowser, IShellWindows, IWebBrowserApp, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SHGetPathFromIDListW,
    SID_STopLevelBrowser, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetClassNameW, GetCursorPos, IsWindowVisible, WindowFromPoint};
use windows::core::Interface;

pub fn under_cursor() -> Option<PathBuf> {
    let mut at = POINT::default();
    let mut class = [0u16; 32];
    // SAFETY: o que se escreve é nosso, com o tamanho dito; o COM liga-se e desliga-se neste fio.
    unsafe {
        GetCursorPos(&mut at).ok()?;
        let root = GetAncestor(WindowFromPoint(at), GA_ROOT);
        let length = GetClassNameW(root, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..length]);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let folder = match class.as_str() {
            "Progman" | "WorkerW" => desktop(),
            "CabinetWClass" => explorer(root).ok().flatten(),
            _ => None,
        };
        let folder = folder.map(|folder| pointed(at).map(|name| folder.join(name)).filter(|inside| inside.is_dir()).unwrap_or(folder));
        CoUninitialize();
        folder.filter(|folder| folder.is_dir())
    }
}

unsafe fn desktop() -> Option<PathBuf> {
    // SAFETY: o caminho vem do sistema, acaba em zero e liberta-se aqui.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let found = PathBuf::from(OsString::from_wide(path.as_wide()));
        CoTaskMemFree(Some(path.0.cast()));
        Some(found)
    }
}

/// O nome do que está sob o ponteiro.
unsafe fn pointed(at: POINT) -> Option<String> {
    // SAFETY: só perguntas, no fio que ligou o COM.
    unsafe {
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
        let name = automation.ElementFromPoint(at).ok()?.CurrentName().ok()?.to_string();
        Some(name).filter(|name| !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "..")
    }
}

/// A pasta da vista à vista (com separadores há várias na mesma janela).
unsafe fn explorer(root: HWND) -> windows::core::Result<Option<PathBuf>> {
    // SAFETY: interfaces do sistema, no fio que ligou o COM; o PIDL liberta-se aqui.
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        for index in 0..all.Count()? {
            let Ok(browser) = all.Item(&VARIANT::from(index)).and_then(|item| item.cast::<IWebBrowserApp>()) else { continue };
            if browser.HWND()?.0 as usize != root.0 as usize {
                continue;
            }
            let shell: IShellBrowser = browser.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
            let view = shell.QueryActiveShellView()?;
            if !IsWindowVisible(view.GetWindow()?).as_bool() {
                continue;
            }
            let folder: IPersistFolder2 = view.cast::<IFolderView>()?.GetFolder()?;
            let item = folder.GetCurFolder()?;
            let mut path = [0u16; 260];
            let found = SHGetPathFromIDListW(item, &mut path).as_bool();
            CoTaskMemFree(Some(item.cast()));
            let length = path.iter().position(|unit| *unit == 0).unwrap_or(0);
            return Ok(found.then(|| PathBuf::from(OsString::from_wide(&path[..length]))));
        }
        Ok(None)
    }
}
