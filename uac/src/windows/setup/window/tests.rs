//! A janela verdadeira, sem nunca aparecer: fica escondida, e pinta-se para um ficheiro se `BINDNET_DOCK_SHOTS` disser onde.
use std::sync::mpsc::{TryRecvError, channel};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;

use super::template::ASK;
use super::*;
use crate::windows::system::wide;

/// Trata o que estiver na fila.
fn settle(window: HWND) {
    // SAFETY: a janela é deste fio.
    unsafe {
        let mut message = std::mem::zeroed();
        while PeekMessageW(&mut message, window, 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&message);
        }
    }
}

fn enabled(window: HWND, item: i32) -> bool {
    // SAFETY: só lê.
    unsafe { GetWindowLongW(GetDlgItem(window, item), GWL_STYLE) as u32 & WS_DISABLED == 0 }
}

fn shot(window: HWND, name: &str) {
    let Ok(folder) = std::env::var("BINDNET_DOCK_SHOTS") else { return };
    // SAFETY: tudo o que se cria liberta-se; o tampão tem o tamanho declarado.
    unsafe {
        let mut area: RECT = std::mem::zeroed();
        GetWindowRect(window, &mut area);
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let screen = GetDC(std::ptr::null_mut());
        let (dc, bitmap) = (CreateCompatibleDC(screen), CreateCompatibleBitmap(screen, width, height));
        SelectObject(dc, bitmap);
        SendMessageW(window, WM_PRINT, dc as usize, (PRF_CHILDREN | PRF_CLIENT | PRF_NONCLIENT | PRF_ERASEBKGND) as isize);
        let mut head: BITMAPINFO = std::mem::zeroed();
        head.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        GetDIBits(dc, bitmap, 0, height as u32, pixels.as_mut_ptr().cast(), &mut head, DIB_RGB_COLORS);
        let mut file = b"BM".to_vec();
        for value in [54 + pixels.len() as u32, 0, 54, 40, width as u32, -height as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            file.extend(value.to_le_bytes());
        }
        file.extend(pixels);
        std::fs::write(format!("{folder}/{name}.bmp"), file).unwrap();
        DeleteDC(dc);
        DeleteObject(bitmap);
        ReleaseDC(std::ptr::null_mut(), screen);
    }
}

fn open() -> (HWND, Teller, std::sync::mpsc::Receiver<Typed>) {
    let (send, typed) = channel();
    let window = Window::new(send);
    let teller = window.teller();
    OPEN.set(Some(window));
    let (template, none) = (template(), std::ptr::null_mut());
    // SAFETY: o modelo vive durante a chamada. Sem modal nem visível: nunca aparece no ecrã.
    let window = unsafe { CreateDialogIndirectParamW(none, template.as_ptr().cast(), none, Some(proc), 0) };
    assert!(!window.is_null(), "{}", failed("modelo"));
    settle(window);
    (window, teller, typed)
}

#[test]
fn the_code_is_asked_once_and_only_when_there_is_one() {
    let (window, teller, typed) = open();
    assert!(!enabled(window, CODE) && !enabled(window, IDOK));
    shot(window, "ligar-espera");
    teller.tell(News::Code);
    settle(window);
    assert!(enabled(window, CODE) && !enabled(window, IDOK), "falta escrever");
    let only_view = Grant { view: true, ..Grant::default() };
    assert_eq!(choice::read(window), only_view, "o PIN nunca vem marcado");
    // SAFETY: a janela é deste fio; os textos terminam em zero.
    let write = |text: &str| unsafe { SetDlgItemTextW(window, CODE, wide(text).as_ptr()) };
    write("1234567");
    assert!(!enabled(window, IDOK));
    write("12345678");
    assert!(enabled(window, IDOK));
    // O campo não se pinta escondido: confere-se que fica à vista, entre o texto e os botões.
    let area = |item| {
        // SAFETY: só lê, para uma estrutura desta função.
        unsafe {
            let mut area: RECT = std::mem::zeroed();
            assert_ne!(GetWindowRect(GetDlgItem(window, item), &mut area), 0);
            area
        }
    };
    let (ask, code, button) = (area(ASK), area(CODE), area(IDOK));
    assert!(ask.bottom <= code.top && code.bottom <= button.top && code.right - code.left > 100 && code.bottom - code.top > 15);
    // SAFETY: só lê.
    assert_ne!(unsafe { GetWindowLongW(GetDlgItem(window, CODE), GWL_STYLE) } as u32 & WS_VISIBLE, 0);
    shot(window, "ligar-codigo");
    // SAFETY: como acima.
    let press = |item: i32| unsafe { SendMessageW(window, WM_COMMAND, item as usize, 0) };
    let mark = |item, on| {
        choice::mark(window, item, on);
        press(item);
    };
    mark(VIEW, false);
    assert!(!enabled(window, IDOK) && !enabled(window, FAR), "sem nada marcado não há o que autorizar");
    press(IDOK);
    assert!(typed.try_recv().is_err());
    for (item, on) in [(VIEW, true), (NEAR, false), (FAR, true), (UNLOCK, true)] {
        mark(item, on);
    }
    shot(window, "ligar-tudo");
    for _ in 0..2 {
        press(IDOK);
    }
    assert_eq!(
        (typed.try_recv(), typed.try_recv()),
        (Ok(("12345678".into(), Grant { view: true, far: true, unlock: true, stopped: false })), Err(TryRecvError::Empty))
    );
    assert!(!enabled(window, UNLOCK), "o que se grava é o que fica à vista");
    teller.tell(News::Done);
    settle(window);
    assert!(!enabled(window, CODE) && !enabled(window, IDOK));
    shot(window, "ligar-feito");
    // SAFETY: a janela é deste fio.
    unsafe { DestroyWindow(window) };
    OPEN.set(None);
}

#[test]
fn a_failure_says_why_and_asks_for_nothing() {
    let (window, teller, _typed) = open();
    teller.tell(News::Failed("O código não é o que está no outro computador. Nada ficou ligado: recomece nos dois.".into()));
    settle(window);
    assert!(!enabled(window, CODE) && !enabled(window, IDOK));
    shot(window, "ligar-falhou");
    // SAFETY: a janela é deste fio.
    unsafe { DestroyWindow(window) };
    OPEN.set(None);
}
