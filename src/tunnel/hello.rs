//! Lê o nome (SNI) com que uma ligação TLS se abre. O túnel dos serviços só deixa passar o
//! que se apresenta com o nome do canal dos emparelhados: é por esse nome que o nginx e o
//! backend sabem que o pedido vem de outro nó, e não deste computador.

/// O maior registo TLS.
const RECORD: usize = 16 << 10;

fn take<'a>(data: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (head, rest) = data.split_at_checked(count)?;
    *data = rest;
    Some(head)
}

/// Um campo que traz o seu tamanho à frente, em `width` bytes.
fn sized<'a>(data: &mut &'a [u8], width: usize) -> Option<&'a [u8]> {
    let size = take(data, width)?.iter().fold(0, |size, byte| size << 8 | *byte as usize);
    take(data, size)
}

/// O nome pedido num ClientHello que cabe inteiro no registo.
fn named(mut record: &[u8]) -> Option<&[u8]> {
    if take(&mut record, 1)? != [1] {
        return None;
    }
    let mut hello = sized(&mut record, 3)?;
    // Versão e aleatório; depois sessão, cifras e compressão.
    take(&mut hello, 34)?;
    for width in [1, 2, 1] {
        sized(&mut hello, width)?;
    }
    let mut extensions = sized(&mut hello, 2)?;
    while !extensions.is_empty() {
        let kind = take(&mut extensions, 2)?;
        let mut body = sized(&mut extensions, 2)?;
        if kind == [0, 0] {
            let mut names = sized(&mut body, 2)?;
            return if take(&mut names, 1)? == [0] { sized(&mut names, 2) } else { None };
        }
    }
    None
}

/// `None` enquanto faltam bytes; depois, se a ligação se abre com este nome. Tudo o que
/// não for um ClientHello inteiro num só registo, com o nome certo, fica de fora.
pub fn opens_as(data: &[u8], name: &str) -> Option<bool> {
    let Some(head) = data.first_chunk::<5>() else {
        // Só vale a pena esperar pelo resto de um registo de aperto de mão.
        return if data.first().is_none_or(|kind| *kind == 22) { None } else { Some(false) };
    };
    let size = u16::from_be_bytes([head[3], head[4]]) as usize;
    if head[0] != 22 || head[1] != 3 || size > RECORD {
        return Some(false);
    }
    let record = data.get(5..5 + size)?;
    Some(named(record).is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIRECT: &str = "mesh-direct.bindnet.internal";
    /// O que o `openssl s_client -servername mesh-direct.bindnet.internal` envia.
    const REAL: &str = "16030100dc010000d80303ad6f7e7ec2097869e8055e687d923340d0136a9cb0c63173cd810374cc67ea03203e4812b4530fff70a859a08daa649df0\
        ba72a031c2ae9952c903b17d584642ef000213020100008d00000021001f00001c6d6573682d6469726563742e62696e646e65742e696e7465726e61\
        6c000b000403000102000a00040002001d002300000016000000170000000d00080006080704030804002b0003020304002d00020101003300260024\
        001d00208a5a83cc599aca1017e69fe62276c214d9b6f2848bddbcb99b6f8df410615e1c001b00050400010003";

    fn real() -> Vec<u8> {
        (0..REAL.len() / 2).map(|at| u8::from_str_radix(&REAL[2 * at..2 * at + 2], 16).unwrap()).collect()
    }

    #[test]
    fn a_real_hello_is_read_once_it_is_whole() {
        let hello = real();
        for size in 0..hello.len() {
            assert_eq!(opens_as(&hello[..size], DIRECT), None, "{size}");
        }
        assert_eq!(opens_as(&hello, DIRECT), Some(true));
        assert_eq!(opens_as(&hello, "MESH-direct.bindnet.internal"), Some(true));
        assert_eq!(opens_as(&hello, "loja.a.bnet.com"), Some(false));
        // O que vier a seguir ao registo não muda a resposta.
        assert_eq!(opens_as(&[hello.clone(), vec![23, 3, 3, 0, 1, 0]].concat(), DIRECT), Some(true));
    }

    #[test]
    fn anything_else_stays_out() {
        let hello = real();
        assert_eq!(opens_as(b"GET / HTTP/1.1\r\nHost: loja.a.bnet.com\r\n\r\n", DIRECT), Some(false));
        assert_eq!(opens_as(&[0x80, 0x2e, 1, 0, 2], DIRECT), Some(false));
        assert_eq!(opens_as(&[22, 3, 1, 0xff, 0xff], DIRECT), Some(false));
        // Um ClientHello repartido por dois registos: o primeiro não o traz inteiro.
        let mut split = hello.clone();
        split[3..5].copy_from_slice(&100u16.to_be_bytes());
        assert_eq!(opens_as(&split, DIRECT), Some(false));
        // Outro nome com o mesmo tamanho, e sem nome nenhum.
        let at = hello.windows(4).position(|part| part == b"mesh").unwrap();
        let mut other = hello.clone();
        other[at..at + 4].copy_from_slice(b"loja");
        assert_eq!(opens_as(&other, DIRECT), Some(false));
        let mut nameless = hello.clone();
        nameless[at - 9..at - 7].copy_from_slice(&[0xff, 0x01]);
        assert_eq!(opens_as(&nameless, DIRECT), Some(false));
    }

    /// Qualquer byte trocado, ou qualquer corte, nunca rebenta nem lê fora do registo.
    #[test]
    fn broken_hellos_never_panic() {
        let hello = real();
        for at in 0..hello.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut broken = hello.clone();
                broken[at] = value;
                let _ = opens_as(&broken, DIRECT);
                let _ = opens_as(&broken[..at], DIRECT);
            }
        }
    }
}
