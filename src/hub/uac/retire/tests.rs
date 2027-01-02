use super::*;

const ONE: PublicKey = [1; 32];
const TWO: PublicKey = [2; 32];

fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bindnet-retirar-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn viewers(dir: &Path, agreements: &[(&str, &str)]) -> Vec<PublicKey> {
    let agreements: Vec<_> = agreements.iter().map(|(node, key)| (name(node).unwrap(), agreement(key))).collect();
    due(dir, &agreements).into_iter().map(|due| due.viewer).collect()
}

#[test]
fn only_what_was_given_in_a_past_agreement_is_due() {
    let dir = folder("acordos");
    assert!(record(&dir, "a", "k1", &ONE) && record(&dir, "b", "k2", &TWO));
    assert!(viewers(&dir, &[("a", "k1"), ("b", "k2")]).is_empty());
    assert_eq!(viewers(&dir, &[("a", "k1")]), [TWO], "o acordo acabou");
    assert_eq!(viewers(&dir, &[("a", "outro"), ("b", "k2")]), [ONE], "há um novo com o mesmo nó");
    assert_eq!(viewers(&dir, &[]).len(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_key_given_in_an_agreement_is_remembered() {
    let dir = folder("varias");
    assert!(record(&dir, "a", "k1", &ONE) && record(&dir, "a", "k1", &TWO) && record(&dir, "a", "k1", &ONE));
    let all = due(&dir, &[]);
    assert_eq!(all.len(), 2);
    settle(&dir, &all[0]);
    assert_eq!(viewers(&dir, &[]), [all[1].viewer]);
    settle(&dir, &all[1]);
    assert!(!dir.join("uac/a.viewer").exists());
    let _ = std::fs::remove_dir_all(dir);
}

/// Dá-la outra vez com a retirada a caminho era perdê-la, ou nunca mais a retirar.
#[test]
fn a_key_still_to_be_taken_is_not_given_again() {
    let dir = folder("a-caminho");
    assert!(record(&dir, "a", "antes", &ONE));
    assert!(!record(&dir, "a", "agora", &ONE));
    settle(&dir, &due(&dir, &[])[0]);
    assert!(record(&dir, "a", "agora", &ONE));
    // Não se conseguindo guardar, não se começa.
    std::fs::create_dir_all(dir.join("uac/b.viewer.novo")).unwrap();
    assert!(!record(&dir, "b", "agora", &ONE));
    let _ = std::fs::remove_dir_all(dir);
}

/// Uma linha que não se lê sai, e as outras ficam; sem nenhuma, o ficheiro também.
#[test]
fn a_broken_line_does_not_stay_forever() {
    let dir = folder("estragada");
    assert!(record(&dir, "a", "k1", &ONE));
    let file = dir.join("uac/a.viewer");
    let good = std::fs::read(&file).unwrap();
    std::fs::write(&file, [&good[..], b"\nmarca sem-chave\n\xff\xfe\nsolta"].concat()).unwrap();
    assert_eq!(viewers(&dir, &[]), [ONE]);
    assert_eq!(std::fs::read(&file).unwrap(), good);
    for broken in [&b""[..], b"\xff", b"so uma"] {
        std::fs::write(&file, broken).unwrap();
        assert!(viewers(&dir, &[("a", "k1")]).is_empty() && !file.exists());
    }
    let _ = std::fs::remove_dir_all(dir);
}
