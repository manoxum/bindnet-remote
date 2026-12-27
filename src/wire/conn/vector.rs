//! O mesmo vetor que `VectorTest` no app: os dois lados têm de dar estes bytes. Foi calculado à parte,
//! com a biblioteca `cryptography` do Python.
use tokio::io::duplex;
use x25519_dalek::StaticSecret;

use super::keys::expand;
use super::*;
use crate::wire::sealed;

const PROOF: &str = "eeb411d8451fb5fb7d3209ddbf7696157c206a35ee66c9b0bc65521d659802e2";
const ANSWER: &str = "9192ac152f2483294f1e23affb2cc80ce34933fbd2357380e0532a822e810044";
const KEYS: &str = "1b5970ea6b1ce468d190cc0bec42e54570b7816f799780c43c4e3c121d5364f88e4457564255c0f60f38d40e68c360d7f97aba0f0ad0e63e3fce0feebd6c0e91";
/// MOTION com «ola», e o mesmo depois de renovar a chave.
const FRAME: &str = "00000014bfa6a4e455c607c4020cd85ba0a73858279757ac";
const RENEWAL: &str = "000000115904f003344ee164ab92ba39693abba15c00000014b9b5787982fea17c3076b76ac9e72c2a5d4103c9";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test]
async fn both_apps_agree_on_the_second_handshake() {
    let (key, id) = ([7; 32], *b"\x00\x11\x22\x33\x44\x55\x66\x77\x88\x99\xaa\xbb\xcc\xdd\xee\xff");
    let (near, far) = (StaticSecret::from([1; 32]), StaticSecret::from([2; 32]));
    let mut request = [MAGIC, &[NEW, USB, 1], &id, PublicKey::from(&near).as_bytes()].concat();
    let proof = mac(&key, "client", &[&request]).finalize().into_bytes();
    assert_eq!(hex(&proof), PROOF);
    request.extend(proof);
    let public = PublicKey::from(&far).to_bytes();
    let answer = mac(&key, "server", &[&request, &public]).finalize().into_bytes();
    assert_eq!(hex(&answer), ANSWER);
    let keys = expand(near, public, &key, &request, &[&public[..], &answer].concat()).unwrap();
    assert_eq!(hex(&keys[..]), KEYS);
    let (raw, mut wire) = duplex(1 << 10);
    let (_reader, mut writer) = sealed::open(Box::new(raw), keys[..32].try_into().unwrap(), keys[32..].try_into().unwrap(), true, None);
    for expected in [FRAME, RENEWAL] {
        writer.write(12, b"ola").await.unwrap();
        let mut packet = vec![0; expected.len() / 2];
        wire.read_exact(&mut packet).await.unwrap();
        assert_eq!(hex(&packet), expected);
        writer.wear();
    }
}
