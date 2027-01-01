use anyhow::{Context, Result};

use crate::phone::adb::command;

#[cfg(windows)]
const KNOWN: [&str; 2] = [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe"];
#[cfg(target_os = "macos")]
const KNOWN: [&str; 4] = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
];
#[cfg(target_os = "linux")]
const KNOWN: [&str; 5] = ["google-chrome", "chromium", "chromium-browser", "microsoft-edge", "brave-browser"];

#[cfg(windows)]
const OPENER: &str = "explorer";
#[cfg(target_os = "macos")]
const OPENER: &str = "open";
#[cfg(target_os = "linux")]
const OPENER: &str = "xdg-open";

/// A janela solta tem visor próprio no Linux, e a projeção também no Windows; o resto, e onde ele não puder, é o navegador.
pub fn open_window(address: &str) -> Result<()> {
    // «Projetar neste monitor» pede sempre o visor nativo: é ele que sabe escolher o monitor e
    // pôr-se em ecrã inteiro sem barra; sem ele (`instead`), abre-se o navegador na mesma, sem as duas coisas.
    #[cfg(target_os = "linux")]
    if (address.ends_with("/window") || address.contains("/project/")) && super::native::open(address, |address| drop(browser(address))) {
        return Ok(());
    }
    #[cfg(windows)]
    if address.contains("/project/") && super::win::show::open(address, |address| drop(browser(address))) {
        return Ok(());
    }
    browser(address)
}

/// Um navegador em modo de aplicação parece um programa; sem ele, um separador normal.
fn browser(address: &str) -> Result<()> {
    let app = format!("--app={address}");
    for browser in KNOWN {
        if let Ok(mut child) = command(browser).arg(&app).kill_on_drop(false).spawn() {
            tokio::spawn(async move { child.wait().await });
            return Ok(());
        }
    }
    let mut child = command(OPENER).arg(address).kill_on_drop(false).spawn().context("não há navegador para mostrar o ecrã")?;
    tokio::spawn(async move { child.wait().await });
    Ok(())
}
