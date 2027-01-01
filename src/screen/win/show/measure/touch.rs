//! O rato e o teclado de uma pessoa, e o que ela ouve, para o ensaio da janela.
use unsafe_libopus::{OPUS_APPLICATION_RESTRICTED_LOWDELAY, opus_encode_float, opus_encoder_create, opus_encoder_destroy};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn mouse(flags: u32, (x, y): (i32, i32), data: i32) {
    let mi = MOUSEINPUT { dx: x, dy: y, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    give(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
}

fn give(input: INPUT) {
    // SAFETY: uma entrada completa, com o tamanho dito.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

pub fn key(scan: u16, down: bool) {
    let flags = KEYEVENTF_SCANCODE | if down { 0 } else { KEYEVENTF_KEYUP };
    let ki = KEYBDINPUT { wVk: 0, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    give(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
}

/// Em píxeis do monitor principal.
pub fn move_to((x, y): (i32, i32)) {
    // SAFETY: só lê medidas.
    let (wide, tall) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE, ((x * 65536 + 32768) / wide, (y * 65536 + 32768) / tall), 0);
}

pub fn click() {
    mouse(MOUSEEVENTF_LEFTDOWN, (0, 0), 0);
    mouse(MOUSEEVENTF_LEFTUP, (0, 0), 0);
}

pub fn wheel(notches: i32) {
    mouse(MOUSEEVENTF_WHEEL, (0, 0), notches * 120);
}

pub fn title_in_front() -> String {
    let mut text = [0u16; 256];
    // SAFETY: o tamanho dito é o do texto.
    let length = unsafe { GetWindowTextW(GetForegroundWindow(), text.as_mut_ptr(), text.len() as i32) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

/// Onde está o aviso à vista, e a escala do monitor.
pub fn note() -> Option<(RECT, i32)> {
    // SAFETY: procura uma janela pela classe e lê a sua área.
    unsafe {
        let window: HWND = FindWindowW(windows_sys::w!("BindnetProjectionNote"), std::ptr::null());
        let mut area: RECT = std::mem::zeroed();
        (!window.is_null() && IsWindowVisible(window) != 0 && GetWindowRect(window, &mut area) != 0)
            .then(|| (area, windows_sys::Win32::UI::HiDpi::GetDpiForWindow(window) as i32))
    }
}

/// Meio segundo de um lá baixinho, em pacotes de 5 ms como os do agente.
pub fn tone() -> Vec<Vec<u8>> {
    let mut error = 0;
    // SAFETY: parâmetros aceites pelo Opus, e tamanhos iguais aos dos blocos.
    unsafe {
        let encoder = opus_encoder_create(48_000, 2, OPUS_APPLICATION_RESTRICTED_LOWDELAY, &mut error);
        let wave = |at: usize| (at as f32 / 48_000.0 * 440.0 * std::f32::consts::TAU).sin() * 0.03;
        let packets = (0..100).map(|number| {
            let block: Vec<f32> = (0..240).flat_map(|at| [wave(number * 240 + at); 2]).collect();
            let mut packet = vec![0u8; 1500];
            let size = opus_encode_float(&mut *encoder, block.as_ptr(), 240, packet.as_mut_ptr(), 1500);
            packet.truncate(size as usize);
            [&(number as u64 * 5000).to_be_bytes()[..], &packet].concat()
        });
        let packets = packets.collect();
        opus_encoder_destroy(encoder);
        packets
    }
}
