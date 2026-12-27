//! As medidas uma a uma, para um ensaio: só se escrevem se existir `latency.log` na pasta privada.
//! Cria-se o ficheiro para começar e apaga-se para acabar, sem reiniciar nada.
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

const FILE: &str = "latency.log";
/// Um ficheiro esquecido não enche o disco.
const LARGEST: u64 = 4 << 20;

static PLACE: OnceLock<PathBuf> = OnceLock::new();

pub fn open(dir: &Path) {
    let _ = PLACE.set(dir.join(FILE));
}

/// Uma linha por medida: meio, microssegundos e se o canal estava em uso.
pub fn add(label: &str, sample: Duration, busy: bool) {
    if let Some(place) = PLACE.get() {
        write(place, label, sample, busy);
    }
}

fn write(place: &Path, label: &str, sample: Duration, busy: bool) {
    let Ok(mut file) = OpenOptions::new().append(true).open(place) else { return };
    if file.metadata().is_ok_and(|about| about.len() < LARGEST) {
        let _ = writeln!(file, "{label} {} {}", sample.as_micros(), u8::from(busy));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_writes_when_asked_to() {
        let place = std::env::temp_dir().join(format!("bindnet-latency-{}", std::process::id()));
        write(&place, "usb", Duration::from_micros(420), true);
        assert!(!place.exists());
        std::fs::write(&place, "").unwrap();
        write(&place, "usb", Duration::from_micros(420), true);
        write(&place, "hotspot", Duration::from_millis(2), false);
        assert_eq!(std::fs::read_to_string(&place).unwrap(), "usb 420 1\nhotspot 2000 0\n");
        std::fs::remove_file(&place).unwrap();
    }
}
