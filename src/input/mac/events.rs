//! Criar e enviar eventos do Quartz. Todos levam a nossa marca, para a captura não os
//! devolver a quem os mandou.
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType, CGMouseButton, CGScrollEventUnit,
};

/// «BNRC»: distingue o que este programa injeta.
pub const MARK: i64 = 0x424E_5243;
/// O sistema aceita até 20 unidades de texto por evento.
const TEXT: usize = 20;

pub type Event = CFRetained<CGEvent>;

/// Enviado: já nada nesta máquina o pode parar.
fn post(event: Option<Event>, flags: impl FnOnce(u64) -> u64) -> Option<()> {
    let event = event?;
    CGEvent::set_flags(Some(&event), CGEventFlags(flags(CGEvent::flags(Some(&event)).0)));
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    Some(())
}

fn source() -> Option<CFRetained<CGEventSource>> {
    thread_local! {
        static SOURCE: Option<CFRetained<CGEventSource>> = {
            let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
            CGEventSource::set_user_data(source.as_deref(), MARK);
            // Por omissão, cada evento injetado calava o rato e o teclado verdadeiros um quarto de segundo.
            CGEventSource::set_local_events_suppression_interval(source.as_deref(), 0.0);
            source
        };
    }
    SOURCE.try_with(Clone::clone).ok().flatten()
}

/// Um gesto do rato: tipo, botão, contagem de cliques e quanto se moveu.
pub struct Gesture {
    pub kind: CGEventType,
    pub button: u32,
    pub clicks: i64,
    pub moved: (f64, f64),
}

pub fn mouse(gesture: Gesture, (x, y): (f64, f64), flags: impl FnOnce(u64) -> u64) -> Option<()> {
    let event = CGEvent::new_mouse_event(source().as_deref(), gesture.kind, CGPoint { x, y }, CGMouseButton(gesture.button));
    let set = |field, value| CGEvent::set_integer_value_field(event.as_deref(), field, value);
    set(CGEventField::MouseEventClickState, gesture.clicks);
    // Os jogos e os programas de desenho leem a diferença, e não a posição.
    set(CGEventField::MouseEventDeltaX, gesture.moved.0 as i64);
    set(CGEventField::MouseEventDeltaY, gesture.moved.1 as i64);
    post(event, flags)
}

pub fn wheel(down: i32, right: i32, flags: impl FnOnce(u64) -> u64) -> Option<()> {
    post(CGEvent::new_scroll_wheel_event2(source().as_deref(), CGScrollEventUnit::Pixel, 2, down, right, 0), flags)
}

pub fn key(key: u16, down: bool, again: bool, flags: impl FnOnce(u64) -> u64) -> Option<()> {
    let event = CGEvent::new_keyboard_event(source().as_deref(), key, down);
    CGEvent::set_integer_value_field(event.as_deref(), CGEventField::KeyboardEventAutorepeat, again.into());
    post(event, flags)
}

/// Escreve sem depender da disposição do teclado. As letras de dois códigos não se partem.
pub fn text(text: &str) -> Option<()> {
    let mut part: Vec<u16> = Vec::with_capacity(TEXT);
    let send = |part: &mut Vec<u16>| {
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(source().as_deref(), 0, down);
            // SAFETY: o sistema copia estas `part.len()` unidades antes de voltar.
            unsafe { CGEvent::keyboard_set_unicode_string(event.as_deref(), part.len() as _, part.as_ptr()) };
            post(event, |_| 0)?;
        }
        part.clear();
        Some(())
    };
    for letter in text.chars() {
        if part.len() + letter.len_utf16() > TEXT {
            send(&mut part)?;
        }
        part.extend_from_slice(letter.encode_utf16(&mut [0; 2]));
    }
    if part.is_empty() { Some(()) } else { send(&mut part) }
}

/// Onde está o cursor agora.
pub fn cursor() -> (f64, f64) {
    let now = CGEvent::new(None);
    let at = CGEvent::location(now.as_deref());
    (at.x, at.y)
}
