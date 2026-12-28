//! A prova de que se sabe o PIN ou a senha que o Bindnet deu a este nó, sem os enviar. A mesma conta
//! do painel (`proof.go`) e do app (`AccessProof.kt`), com a chave do acordo em vez da do emparelhamento.
use hmac::{Hmac, Mac};
use sha2::Sha256;

/// Caro de propósito, e igual nos três sítios.
const ROUNDS: u32 = 200_000;

fn mac(key: &[u8]) -> Hmac<Sha256> {
    <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC aceita qualquer tamanho")
}

fn sum(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = mac(key);
    parts.iter().for_each(|part| mac.update(part));
    mac.finalize().into_bytes().into()
}

/// PBKDF2-SHA256 de um só bloco.
fn stored(secret: &str, node: &str) -> [u8; 32] {
    let start = mac(secret.as_bytes());
    let round = |data: &[&[u8]]| -> [u8; 32] {
        let mut mac = start.clone();
        data.iter().for_each(|part| mac.update(part));
        mac.finalize().into_bytes().into()
    };
    let mut last = round(&[b"bindnet-remote-password:", node.as_bytes(), &1u32.to_be_bytes()]);
    let mut key = last;
    for _ in 1..ROUNDS {
        last = round(&[&last]);
        key.iter_mut().zip(last).for_each(|(all, one)| *all ^= one);
    }
    key
}

/// Demora: fora do fio principal.
pub fn proof(secret: &str, node: &str, agreement: &[u8; 32], code: &str) -> String {
    let bound = sum(agreement, &[b"bindnet-remote-password-v2:", &stored(secret, node)]);
    sum(&bound, &[b"bindnet-remote-proof:", code.as_bytes()]).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn is_the_same_sum_the_phone_does() {
        let proof = super::proof("2580", "00112233-4455-6677-8899-aabbccddeeff", &[7; 32], "abc");
        assert_eq!(proof, "5c55fd43bea2bbe4ed7d3dfdfd92a75309bc900637b112ad2c688ec215c6477f");
    }
}
