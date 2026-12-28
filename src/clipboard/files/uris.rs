//! `text/uri-list`: endereços `file://`, um por linha.
use std::path::PathBuf;

/// Só ficheiros deste computador; o resto (outros esquemas, outra máquina) fica de fora.
pub fn read(data: &[u8]) -> Vec<PathBuf> {
    let lines = data.split(|byte| *byte == b'\n').map(|line| line.strip_suffix(b"\r").unwrap_or(line));
    lines
        .filter_map(|line| {
            let rest = line.strip_prefix(b"file://")?;
            let path = rest.strip_prefix(b"localhost").unwrap_or(rest);
            path.starts_with(b"/").then(|| decode(path)).flatten()
        })
        .collect()
}

fn decode(text: &[u8]) -> Option<PathBuf> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        if text[at] == b'%' {
            let code = std::str::from_utf8(text.get(at + 1..at + 3)?).ok()?;
            bytes.push(u8::from_str_radix(code, 16).ok()?);
            at += 3;
        } else {
            bytes.push(text[at]);
            at += 1;
        }
    }
    if bytes.contains(&0) {
        return None;
    }
    #[cfg(unix)]
    return Some(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes).into());
    #[cfg(not(unix))]
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

pub fn write(paths: &[PathBuf]) -> String {
    let mut list = String::new();
    for path in paths {
        list.push_str("file://");
        for byte in path.as_os_str().as_encoded_bytes() {
            match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => list.push(*byte as char),
                _ => list.push_str(&format!("%{byte:02X}")),
            }
        }
        list.push_str("\r\n");
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_survive_the_round_trip_and_bad_lines_are_ignored() {
        let paths = vec![PathBuf::from("/tmp/a b/ção #1%.txt"), PathBuf::from("/x\ny")];
        assert_eq!(read(write(&paths).as_bytes()), paths);
        let bad = b"# nota\r\nhttp://x/y\r\nfile://outra/x\r\nfile:///a%zz\r\nfile:///a%0\r\nfile:///a%00\r\n\xff\r\n";
        assert!(read(bad).is_empty());
        assert_eq!(read(b"file://localhost/a"), [PathBuf::from("/a")]);
    }
}
