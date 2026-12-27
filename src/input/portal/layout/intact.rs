//! O GNOME 50 cai, e leva a sessão toda, se lhe mudarem a disposição dos ecrãs depois de um
//! monitor virtual ter saído, por muito que se espere. Por isso só se mexe na disposição
//! enquanto nenhum tiver saído neste GNOME; a marca fica fora do programa, que pode reiniciar.
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use zbus::Connection;
use zbus::fdo::DBusProxy;

use super::super::mirror::DISPLAY;

const MARK: &str = "bindnet-virtual-monitor";
/// Um monitor virtual já saiu.
const GONE: &str = "retirado";

/// Nenhum monitor virtual saiu ainda deste GNOME? Na dúvida, saiu.
pub async fn intact() -> bool {
    match place().await {
        Ok((mark, gnome)) => whole(std::fs::read_to_string(mark).ok(), &gnome, &owner()),
        Err(_) => false,
    }
}

/// Vai existir um monitor virtual deste programa. Se o programa acabar, o monitor sai com ele
/// e a marca, que leva o seu número, deixa de valer como inteira.
pub async fn claim() {
    if intact().await {
        write(&owner()).await;
    }
}

/// Um monitor virtual vai sair.
pub async fn spoil() {
    write(GONE).await;
}

fn owner() -> String {
    std::process::id().to_string()
}

async fn write(state: &str) {
    if let Ok((mark, gnome)) = place().await {
        let _ = std::fs::write(mark, format!("{gnome}\n{state}"));
    }
}

/// Sem marca, ou de outro GNOME, nada saiu; deste, só se for deste programa e nada tiver saído.
fn whole(mark: Option<String>, gnome: &str, owner: &str) -> bool {
    let Some(text) = mark else { return true };
    let (of, state) = text.split_once('\n').unwrap_or((&text, ""));
    of != gnome || state == owner
}

/// O ficheiro da marca e o que identifica este GNOME: outro início de sessão muda-o.
async fn place() -> Result<(PathBuf, String)> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").context("sem pasta da sessão")?;
    let bus = Connection::session().await?;
    let proxy = DBusProxy::new(&bus).await?;
    let (session, gnome) = (proxy.get_id().await?, proxy.get_name_owner(DISPLAY.try_into()?).await?);
    Ok((Path::new(&folder).join(MARK), format!("{session} {gnome}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screens_move_only_while_no_virtual_monitor_left() {
        let mark = |text: &str| Some(text.to_string());
        assert!(whole(None, "a :1.2", "7"));
        assert!(whole(mark("a :1.2\n7"), "a :1.2", "7"));
        // Outro programa (o monitor dele saiu com ele), um monitor retirado e a marca antiga.
        for text in ["a :1.2\n8", "a :1.2\nretirado", "a :1.2"] {
            assert!(!whole(mark(text), "a :1.2", "7"), "{text}");
        }
        assert!(whole(mark("b :1.2\nretirado"), "a :1.2", "7") && whole(mark("a :1.20\n8"), "a :1.2", "7"));
    }
}
