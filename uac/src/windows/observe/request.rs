//! O pedido a que se responde: o `consent.exe`, seguro por um identificador aberto, e a janela dele em foco.
use bindnet_uac::Desktop;
use bindnet_uac::view::{Look, Picture, Prompt, Watch, covers};
use windows_sys::Win32::Foundation::{FILETIME, HANDLE, HWND, POINT, RECT, WAIT_TIMEOUT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, WindowFromPoint,
};

mod grab;

use super::consent::{logon, verified};
use super::{receiving, unlocked};
use crate::windows::system::Handle;

/// Onde está o que se capta, em píxeis do ecrã.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

pub struct Target {
    session: u32,
    pid: u32,
    born: u64,
    /// Enquanto estiver aberto, o número do processo não passa para outro.
    process: Handle,
}

impl Target {
    /// Só um `consent.exe` verdadeiro, conferido já com o identificador aberto.
    pub fn open(session: u32, pid: u32) -> Option<Self> {
        let none = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut born, mut ended, mut kernel, mut user) = (none, none, none, none);
        // SAFETY: estruturas nossas; o que se abre fecha-se.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid);
            if process.is_null() {
                return None;
            }
            let process = Handle(process);
            if GetProcessTimes(process.0, &mut born, &mut ended, &mut kernel, &mut user) == 0 || !verified(pid, session) {
                return None;
            }
            let born = u64::from(born.dwHighDateTime) << 32 | u64::from(born.dwLowDateTime);
            Some(Self { session, pid, born, process })
        }
    }

    /// Para esperar pelo fim dele.
    pub fn process(&self) -> HANDLE {
        self.process.0
    }

    pub fn alive(&self) -> bool {
        // SAFETY: o identificador está aberto.
        unsafe { WaitForSingleObject(self.process.0, 0) == WAIT_TIMEOUT }
    }

    /// Tudo perguntado agora; o que não se souber fica a «não».
    fn watch(&self) -> (Watch, Place) {
        // SAFETY: sem argumentos.
        let window = unsafe { GetForegroundWindow() };
        let (place, over) = place(window, self.pid).unwrap_or((Place::default(), true));
        let desktop =
            Desktop { secure: receiving().eq_ignore_ascii_case("Winlogon"), consent: self.alive(), unlocked: unlocked(self.session), ..Desktop::default() };
        let prompt = Prompt { process: self.pid, born: self.born, window: window as usize as u64 };
        let focus = (place != Place::default() && bare(prompt, place)).then_some(prompt);
        // Só se pergunta quando o resto já deixava: sem isso não se mostra na mesma.
        let mut watch = Watch { desktop, focus, covers: over, menu: false };
        watch.menu = watch.prompt().is_some() && logon(self.session);
        (watch, place)
    }

    /// A imagem do pedido e onde estava, se antes e depois de captar era ele e não se mexeu.
    pub fn look(&self) -> Option<(Look, Place)> {
        let (before, place) = self.watch();
        before.prompt()?;
        let pixels = grab::grab(place)?;
        let (after, then) = self.watch();
        let picture = Picture::captured(place.width as usize, place.height as usize, &pixels)?;
        (then == place).then(|| Look::taken(&before, picture, &after)).flatten().map(|look| (look, place))
    }

    /// Ainda é este pedido, no mesmo sítio?
    pub fn still(&self, prompt: Prompt, place: Place) -> bool {
        let (watch, now) = self.watch();
        watch.prompt() == Some(prompt) && now == place
    }
}

/// Capta-se um retângulo do ecrã, e não a janela: nada pode estar por cima, no meio nem perto dos cantos (que são
/// redondos).
fn bare(prompt: Prompt, Place { left, top, width, height }: Place) -> bool {
    let (x, y) = (12.min(width / 2), 12.min(height / 2));
    [(width / 2, height / 2), (x, y), (width - 1 - x, y), (x, height - 1 - y), (width - 1 - x, height - 1 - y)]
        .into_iter()
        .all(|(x, y)| owns(prompt, left + x, top + y))
}

/// O ponto do ecrã pertence mesmo à janela deste pedido, e não a outra por cima.
pub fn owns(prompt: Prompt, x: i32, y: i32) -> bool {
    // SAFETY: só números; uma janela que saiu dá zero.
    unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) as usize as u64 == prompt.window }
}

/// O retângulo visível (sem as margens invisíveis) e se é tão largo ou tão alto como o ecrã.
fn place(window: HWND, owner: u32) -> Option<(Place, bool)> {
    let empty = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let (mut whole, mut frame, mut pid) = (empty, empty, 0);
    // SAFETY: estruturas nossas com o tamanho declarado; uma janela que saiu só faz falhar.
    unsafe {
        if window.is_null()
            || GetWindowThreadProcessId(window, &mut pid) == 0
            || pid != owner
            || IsWindowVisible(window) == 0
            || GetWindowRect(window, &mut whole) == 0
        {
            return None;
        }
        if DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut frame).cast(), size_of::<RECT>() as u32) == 0 {
            whole = RECT {
                left: whole.left.max(frame.left),
                top: whole.top.max(frame.top),
                right: whole.right.min(frame.right),
                bottom: whole.bottom.min(frame.bottom),
            };
        }
        let mut about: MONITORINFO = std::mem::zeroed();
        about.cbSize = size_of::<MONITORINFO>() as u32;
        let known = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut about) != 0;
        let (screen, width, height) = (about.rcMonitor, whole.right - whole.left, whole.bottom - whole.top);
        let over = !known || covers((width, height), (screen.right - screen.left, screen.bottom - screen.top));
        (width > 0 && height > 0).then_some((Place { left: whole.left, top: whole.top, width, height }, over))
    }
}
