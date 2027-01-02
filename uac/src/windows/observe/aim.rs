//! Para onde iria o gesto: à secretária segura também chegam o menu do Ctrl+Alt+Del e o bloqueio, e um clique ou uma
//! tecla só contam no pedido a que se responde.
use bindnet_uac::{Aim, Gesture};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, WindowFromPoint};

/// O pedido, pelo processo e não pela janela: uma lista ou um aviso que ele abra são janelas dele.
pub fn aimed(prompt: u32, gesture: &Gesture) -> bool {
    match gesture.aim() {
        Aim::Nowhere => true,
        // SAFETY: sem argumentos.
        Aim::Focus => belongs(unsafe { GetForegroundWindow() }, prompt),
        Aim::Pointer => {
            let mut at = POINT { x: 0, y: 0 };
            // SAFETY: `at` é nosso; uma janela que entretanto saiu dá zero.
            unsafe { belongs(GetForegroundWindow(), prompt) && GetCursorPos(&mut at) != 0 && belongs(GetAncestor(WindowFromPoint(at), GA_ROOT), prompt) }
        }
    }
}

/// Na dúvida, não.
fn belongs(window: HWND, process: u32) -> bool {
    let mut owner = 0;
    // SAFETY: `owner` é nosso; uma janela que saiu só faz falhar.
    !window.is_null() && unsafe { GetWindowThreadProcessId(window, &mut owner) } != 0 && owner == process
}

#[cfg(test)]
mod tests {
    use bindnet_uac::Key;

    use super::*;

    /// Só lê: nem mexe no rato nem abre janelas.
    #[test]
    fn what_presses_needs_the_prompt_and_what_lets_go_does_not() {
        // Este processo não tem nenhuma janela: nunca está em foco nem debaixo do cursor.
        let own = std::process::id();
        for gesture in [Gesture::Button(0, true), Gesture::Wheel(0, 120), Gesture::Key(Key::Enter, true), Gesture::Key(Key::Escape, true)] {
            assert!(!aimed(own, &gesture), "{gesture:?}");
        }
        for gesture in [Gesture::Move(3, 4), Gesture::Button(0, false), Gesture::Key(Key::Enter, false)] {
            assert!(aimed(own, &gesture), "{gesture:?}");
        }
        assert!(!belongs(std::ptr::null_mut(), own));
        let started = std::time::Instant::now();
        for _ in 0..1000 {
            aimed(own, &Gesture::Button(0, true));
        }
        println!("mil conferências em {:?}", started.elapsed());
    }
}
