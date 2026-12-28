//! Quanto cabe num lote: o que o canal aguenta e o que o disco tem livre.
use std::path::Path;

use super::manifest::{Entry, MAX_TOTAL};
use crate::link::Set;

/// Sem um meio rápido aberto (Bluetooth, internet direta ou gateway) um lote grande durava horas.
pub const MAX_SLOW: u64 = 32 << 20;
const SLOW: [&str; 3] = ["bluetooth", "p2p", "gateway"];
/// O disco não fica a zero.
const SPARE: u64 = 256 << 20;

pub fn total(entries: &[Entry]) -> u64 {
    entries.iter().fold(0, |all, entry| all.saturating_add(entry.size))
}

pub fn limit(links: &Set) -> u64 {
    let fast = links.links().iter().any(|link| !SLOW.contains(&link.medium.kind));
    if fast { MAX_TOTAL } else { MAX_SLOW }
}

/// Sem se conseguir saber, segue-se: uma escrita que falhe acaba o lote.
pub fn fits(dir: &Path, size: u64) -> bool {
    free(dir).is_none_or(|free| free >= size.saturating_add(SPARE))
}

#[cfg(unix)]
fn free(dir: &Path) -> Option<u64> {
    let path = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()).ok()?;
    // SAFETY: `path` acaba em zero e `stat` é nosso, do tamanho que o sistema pede.
    let stat = unsafe {
        let mut stat: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut stat) == 0).then_some(stat)?
    };
    #[allow(clippy::useless_conversion, clippy::unnecessary_cast)] // Os tipos mudam de sistema para sistema.
    Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

#[cfg(windows)]
fn free(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let path: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0;
    // SAFETY: `path` acaba em zero; o sistema só escreve em `free`.
    let found = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (found != 0).then_some(free)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{Link, Medium};

    #[tokio::test]
    async fn a_slow_channel_carries_less() {
        let links = Set::new(true);
        let add = |kind: &'static str| links.add(Link::new(Medium { kind, name: kind.into() }, kind.into(), kind.into(), true));
        assert!(add("bluetooth"));
        assert_eq!(limit(&links), MAX_SLOW);
        assert!(add("usb"));
        assert_eq!(limit(&links), MAX_TOTAL);
    }

    #[test]
    fn a_full_disk_is_refused() {
        let dir = std::env::temp_dir();
        assert!(fits(&dir, 1) && !fits(&dir, u64::MAX - SPARE));
    }
}
