//! O registo do ensaio, um ficheiro de texto na pasta protegida.
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::OnceLock;
use std::time::Instant;

use super::folder;

pub const FILE: &str = "probe.txt";

/// Acrescenta uma linha, com os milissegundos desde a primeira deste processo.
pub fn line(text: &str) {
    static START: OnceLock<Instant> = OnceLock::new();
    let at = START.get_or_init(Instant::now).elapsed().as_millis();
    // Só se vê numa consola: o serviço não tem nenhuma.
    eprintln!("[{at:>6} ms] {text}");
    let Ok(folder) = folder::path() else { return };
    // Sem a pasta que o `run` criou, não se escreve em lado nenhum.
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(folder.join(FILE)) {
        let _ = writeln!(file, "[{at:>6} ms] {text}");
    }
}
