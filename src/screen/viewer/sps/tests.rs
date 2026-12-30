use super::without_reordering;

/// O SPS de uma imagem 1080p da placa, sem a VUI, seguido de um PPS e do começo de uma fatia.
const SILENT: [u8; 13] = [0x27, 0x64, 0x00, 0x2a, 0xac, 0x11, 0x12, 0x80, 0x78, 0x02, 0x27, 0xe5, 0x40];
const REST: [u8; 10] = [0, 0, 0, 1, 0x28, 0xee, 0, 0, 1, 0x25];

fn unit(sps: &[u8]) -> Vec<u8> {
    [&[0, 0, 0, 1][..], sps, &REST].concat()
}

#[test]
fn says_once_that_pictures_are_not_reordered() {
    let told = without_reordering(&unit(&SILENT)).expect("faltava a indicação");
    assert!(told.starts_with(&[0, 0, 0, 1, 0x27, 0x64, 0x00, 0x2a]) && told.ends_with(&REST));
    assert!(told.len() > unit(&SILENT).len());
    assert_eq!(without_reordering(&told), None, "já o diz");
}

#[test]
fn leaves_alone_what_it_does_not_understand() {
    assert_eq!(without_reordering(&unit(&SILENT[..6])), None);
    assert_eq!(without_reordering(&REST), None);
    assert_eq!(without_reordering(&[]), None);
}
