//! Sanear o nome (e a pasta de origem) de um ficheiro largado na janela, antes de o entregar ao
//! centro. Nunca escolhe onde o ficheiro fica no disco - isso é sempre um nome ao acaso
//! (`upload::store`/`Spool`); isto é só o que se mostra, e que quem aceita do outro lado volta a
//! criar como pastas.
use super::super::serve::header;

/// Só o nome, sem caminhos nem carateres de controlo; a página manda-o com `encodeURIComponent`.
pub(super) fn name(encoded: &str) -> String {
    let text = decode(encoded);
    let name: String = text.rsplit(['/', '\\']).next().unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect();
    if name.trim_matches(['.', ' ']).is_empty() { "ficheiro".into() } else { name }
}

/// O nome com a pasta de origem, se `X-Relative-Path` a trouxe (uma pasta largada na janela); sem
/// ela, só o nome, como sempre. Sem `..`, sem carateres de controlo, cada nível com um nome só seu.
pub(super) fn dropped(head: &str) -> String {
    let relative = header(head, "x-relative-path").map(decode).filter(|value| !value.trim().is_empty());
    let Some(relative) = relative else { return name(header(head, "x-name").unwrap_or_default()) };
    let levels: Vec<String> = relative.split(['/', '\\']).filter(|part| !part.is_empty()).map(level).take(12).collect();
    if levels.is_empty() { "ficheiro".into() } else { levels.join("/") }
}

/// Um nível da pasta (ou o próprio ficheiro): `..`/`.`/vazio desaparecem, nunca saem daqui.
fn level(raw: &str) -> String {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).take(180).collect();
    match cleaned.trim_matches(['.', ' ']) {
        "" => "ficheiro".into(),
        clean => clean.to_string(),
    }
}

/// `encodeURIComponent` ao contrário.
fn decode(encoded: &str) -> String {
    let (mut bytes, mut rest) = (vec![], encoded.as_bytes());
    while let Some((&first, after)) = rest.split_first() {
        let code = (first == b'%').then(|| after.get(..2)).flatten();
        match code.and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok()) {
            Some(byte) => (bytes.push(byte), rest = &after[2..]),
            None => (bytes.push(first), rest = after),
        };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_name_has_no_folder() {
        assert_eq!(name("..%2F%C3%A7%20a.txt"), "ç a.txt");
        assert_eq!(name(""), "ficheiro");
    }

    #[test]
    fn dropped_path_keeps_safe_folders() {
        assert_eq!(dropped("X-Relative-Path: pasta%2Fsub%2Fficheiro.txt\r\n"), "pasta/sub/ficheiro.txt");
        assert_eq!(dropped("X-Relative-Path: ..%2F..%2Fficheiro.txt\r\n"), "ficheiro/ficheiro/ficheiro.txt");
    }

    #[test]
    fn without_relative_path_falls_back_to_name() {
        assert_eq!(dropped("X-Name: ..%2F%C3%A7%20a.txt\r\n"), "ç a.txt");
    }
}
