//! De quem é o rato que se mexe. Quem vê a projeção desenha o seu, e por isso a imagem vai sem ele; mas se for
//! outro a mexê-lo (outro computador, a pessoa sentada, outro programa), só se vê se vier na imagem.
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Depois de um gesto de quem vê, o sistema ainda leva um pouco a mexer o rato: esse movimento é dele.
const SETTLES: Duration = Duration::from_millis(250);

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
/// Quando quem vê mexeu o rato pela última vez, em milésimos desde START; zero é nunca.
static STEERED: AtomicU64 = AtomicU64::new(0);

/// Quem está a ver acabou de mexer o rato sobre a imagem.
pub fn steered_by_viewer() {
    STEERED.store(START.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
}

fn viewer_steers() -> bool {
    let at = STEERED.load(Ordering::Relaxed);
    at != 0 && START.elapsed().as_millis() as u64 + 1 < at + SETTLES.as_millis() as u64
}

/// Diz se o rato tem de ir na imagem.
pub struct Whose {
    at: (i32, i32),
    shown: bool,
}

impl Whose {
    pub fn new() -> Whose {
        Whose { at: place().unwrap_or_default(), shown: false }
    }

    /// O que passou a ser, se mudou.
    pub fn changed(&mut self) -> Option<bool> {
        self.follow(place()?, viewer_steers())
    }

    fn follow(&mut self, at: (i32, i32), viewer: bool) -> Option<bool> {
        let moved = std::mem::replace(&mut self.at, at) != at;
        let shown = !viewer && (self.shown || moved);
        (std::mem::replace(&mut self.shown, shown) != shown).then_some(shown)
    }
}

fn place() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: estrutura local. Com o UAC à frente o sistema recusa, e fica como estava.
    unsafe { GetCursorPos(&mut at) }.ok().map(|()| (at.x, at.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_is_in_the_picture_only_when_someone_else_moves_it() {
        let mut whose = Whose { at: (5, 5), shown: false };
        assert_eq!(whose.follow((5, 5), false), None, "parado, quem vê tem o seu");
        assert_eq!(whose.follow((6, 5), false), Some(true), "outro mexeu-o");
        assert_eq!(whose.follow((6, 5), false), None, "parado, continua à vista");
        assert_eq!(whose.follow((7, 5), true), Some(false), "agora é quem vê");
        assert_eq!(whose.follow((7, 5), false), None, "quem vê parou: não aparece um segundo");
        assert_eq!(whose.follow((9, 9), false), Some(true));
    }
}
