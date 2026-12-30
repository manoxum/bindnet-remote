//! O que o histórico diz de um lote: só o primeiro nome.
use std::path::PathBuf;

/// O nome do primeiro, sem o caminho.
pub(super) fn first_name(paths: &[PathBuf]) -> String {
    let name = paths.first().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    name.chars().filter(|c| !c.is_control()).take(120).collect()
}
