//! A pasta por baixo do ponteiro no GNOME: o ambiente de trabalho, ou a janela do Ficheiros
//! (Nautilus), que diz pelo D-Bus que pasta cada janela mostra. Sem resposta, Transferências.
use std::collections::HashMap;
use std::path::PathBuf;

use serde::Deserialize;
use zbus::zvariant::OwnedValue;

/// O que a extensão viu onde se largou.
#[derive(Deserialize, Default)]
pub struct Spot {
    /// `desktop`, `window` (uma pasta), `app` (outra aplicação) ou `none`.
    #[serde(default)]
    pub at: String,
    /// O caminho D-Bus da janela GTK e o título dela.
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cancelled: bool,
    /// A janela, para se lá poder arrastar depois.
    #[serde(default)]
    pub id: u64,
}

pub async fn folder(spot: Spot) -> Option<PathBuf> {
    let found = match spot.at.as_str() {
        "desktop" => desktop().await,
        "window" if !spot.path.is_empty() => shown(&spot).await,
        _ => None,
    };
    found.filter(|folder| folder.is_dir())
}

async fn desktop() -> Option<PathBuf> {
    let out = tokio::process::Command::new("xdg-user-dir").arg("DESKTOP").output().await.ok()?;
    let path = String::from_utf8(out.stdout).ok()?;
    Some(PathBuf::from(path.trim_end()))
}

/// Com vários separadores, o que tem o nome no título; senão o primeiro.
async fn shown(spot: &Spot) -> Option<PathBuf> {
    let bus = zbus::Connection::session().await.ok()?;
    let name = "org.freedesktop.FileManager1";
    let ask = (name, "OpenWindowsWithLocations");
    let reply = bus.call_method(Some(name), "/org/freedesktop/FileManager1", Some("org.freedesktop.DBus.Properties"), "Get", &ask);
    let value: OwnedValue = reply.await.ok()?.body().deserialize().ok()?;
    let mut windows: HashMap<String, Vec<String>> = value.try_into().ok()?;
    pick(windows.remove(&spot.path)?, &spot.title)
}

fn pick(locations: Vec<String>, title: &str) -> Option<PathBuf> {
    let paths: Vec<PathBuf> = locations.iter().filter_map(|uri| local(uri)).collect();
    let titled = paths.iter().find(|path| path.file_name().is_some_and(|name| name == title));
    titled.or(paths.first()).cloned()
}

fn local(uri: &str) -> Option<PathBuf> {
    let mut bytes = uri.strip_prefix("file://")?.bytes();
    let mut path = vec![];
    while let Some(byte) = bytes.next() {
        path.push(match byte {
            b'%' => u8::from_str_radix(std::str::from_utf8(&[bytes.next()?, bytes.next()?]).ok()?, 16).ok()?,
            byte => byte,
        });
    }
    Some(PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_named_in_the_title_wins() {
        let tabs = vec!["file:///tmp/a".into(), "file:///tmp/fotos%20novas".into(), "trash:///".into()];
        assert_eq!(pick(tabs.clone(), "fotos novas"), Some("/tmp/fotos novas".into()));
        assert_eq!(pick(tabs, "outro"), Some("/tmp/a".into()));
    }
}
