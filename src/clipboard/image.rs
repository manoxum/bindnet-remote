//! A imagem copiada, sempre em PNG: é o que passa entre computadores.
#[cfg(test)]
pub use fake::{COPIED_IMAGE, PASTED_IMAGES, read, write};
#[cfg(not(test))]
pub use system::{read, write};

/// Uma captura de vários ecrãs grandes cabe; é também o teto de um canal lento.
pub const MAX_IMAGE: usize = 32 << 20;
/// Pequena em bytes mas enorme ao abrir: não se entrega a nenhum programa.
const MAX_PIXELS: u64 = 64 << 20;

/// PNG, dentro dos limites de tamanho.
pub fn valid(png: &[u8]) -> bool {
    let side = |at: usize| png.get(at..at + 4).and_then(|four| four.try_into().ok()).map(u32::from_be_bytes);
    let (Some(width), Some(height)) = (side(16), side(20)) else { return false };
    let pixels = u64::from(width) * u64::from(height);
    png.len() <= MAX_IMAGE && png.starts_with(b"\x89PNG\r\n\x1a\n") && pixels > 0 && pixels <= MAX_PIXELS
}

#[cfg(all(target_os = "linux", not(test)))]
mod system {
    use crate::clipboard::linux::{get, put};

    const PNG: &str = "image/png";

    pub async fn read() -> Option<Vec<u8>> {
        get(PNG).await.filter(|data| super::valid(data))
    }

    pub async fn write(png: &[u8]) {
        put("clipboard", PNG, png).await;
    }
}

/// Pelo PowerShell, como o texto. A tecla Print Screen só deixa um mapa de bits (CF_DIB), que
/// passa a PNG; ao escrever vão os dois formatos, «PNG» e o mapa de bits.
#[cfg(all(windows, not(test)))]
mod system {
    use std::process::Stdio;
    use std::time::Duration;

    use tokio::io::AsyncWriteExt;
    use tokio::time::timeout;

    use crate::clipboard::windows::powershell;

    const PATIENCE: Duration = Duration::from_secs(10);
    const READ: &str = "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;$d=[Windows.Forms.Clipboard]::GetDataObject();if(!$d){exit};\
        $m=New-Object IO.MemoryStream;if($d.GetDataPresent('PNG')){$s=$d.GetData('PNG');if($s -is [IO.Stream]){$s.CopyTo($m)}};\
        if($m.Length -eq 0){$i=[Windows.Forms.Clipboard]::GetImage();if($i){$i.Save($m,[Drawing.Imaging.ImageFormat]::Png)}};\
        $o=[Console]::OpenStandardOutput();$m.WriteTo($o);$o.Flush()";
    const WRITE: &str = "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;$m=New-Object IO.MemoryStream;\
        [Console]::OpenStandardInput().CopyTo($m);$m.Position=0;$d=New-Object Windows.Forms.DataObject;\
        $d.SetImage([Drawing.Image]::FromStream($m));$m.Position=0;$d.SetData('PNG',$false,$m);[Windows.Forms.Clipboard]::SetDataObject($d,$true)";

    pub async fn read() -> Option<Vec<u8>> {
        let done = timeout(PATIENCE, powershell(READ).output()).await.ok()?.ok().filter(|done| done.status.success())?;
        Some(done.stdout).filter(|data| super::valid(data))
    }

    pub async fn write(png: &[u8]) {
        let Ok(mut child) = powershell(WRITE).stdin(Stdio::piped()).stdout(Stdio::null()).spawn() else { return };
        if let Some(mut input) = child.stdin.take() {
            let _ = input.write_all(png).await;
        }
        let _ = timeout(PATIENCE, child.wait()).await;
    }
}

/// No macOS ainda não há imagens: não se anuncia.
#[cfg(all(target_os = "macos", not(test)))]
mod system {
    pub async fn read() -> Option<Vec<u8>> {
        None
    }

    pub async fn write(_: &[u8]) {}
}

/// Os testes não tocam no que a pessoa copiou.
#[cfg(test)]
mod fake {
    use std::cell::RefCell;

    thread_local! {
        pub static COPIED_IMAGE: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
        pub static PASTED_IMAGES: RefCell<Vec<Vec<u8>>> = const { RefCell::new(vec![]) };
    }

    pub async fn read() -> Option<Vec<u8>> {
        Some(COPIED_IMAGE.with_borrow(Vec::clone)).filter(|png| super::valid(png))
    }

    pub async fn write(png: &[u8]) {
        PASTED_IMAGES.with_borrow_mut(|all| all.push(png.to_vec()));
    }
}
