//! Imagens e ficheiros pela cadeia.
use super::*;
use crate::clipboard::image::{COPIED_IMAGE, PASTED_IMAGES};
use crate::hub::Hub;
use crate::hub::clipboard::News;
use crate::hub::clipboard::image::Picture;

fn png() -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    data.extend([0, 0, 0, 8, 0, 0, 0, 8]);
    data.extend(big());
    data
}

#[tokio::test]
async fn a_screenshot_on_c_reaches_a() {
    let tree = Tree::new("cadeia-imagem");
    let (a, b, _c) = chain(&tree.0).await;
    COPIED.set(String::new());
    COPIED_IMAGE.set(png());
    // `a` pede mesmo: sem pedir não aceitava nada de `b`.
    look(&a, |hub| hub.request_clipboard(ID));
    settle().await;
    look(&b, |hub| hub.clip_news(FAR, News::Picture(Picture::Arrived(png()))));
    // Espera pelo resultado: numa máquina ocupada um tempo fixo não chega.
    for _ in 0..50 {
        if PASTED_IMAGES.with_borrow(Vec::len) >= 2 {
            break;
        }
        sleep(Duration::from_millis(100)).await;
    }
    sleep(Duration::from_millis(200)).await;
    // Uma em `b`, vinda de `c`; outra em `a`, vinda de `b`.
    assert_eq!(PASTED_IMAGES.with_borrow(Vec::len), 2);
}

#[tokio::test]
async fn files_from_a_go_on_to_c_unless_b_switched_them_off() {
    let tree = Tree::new("cadeia-ficheiros");
    let (_a, b, _c) = chain(&tree.0).await;
    // `c` passa a aceitar ficheiros; `a` já os entregou a `b`.
    look(&_c, |hub| {
        let mut node = hub.peers[FAR].node.clone();
        (node.clipboard, node.clipboard_files) = (true, true);
        hub.peers.get_mut(FAR).unwrap().update(node);
    });
    settle().await;
    COPIED_FILES.set(vec![tree.0.join("copiar")]);
    look(&b, |hub| hub.clip_news(ID, News::Written));
    let done = pasted().await.expect("chegou a c");
    assert!(done[0].starts_with(store::of_node(&tree.0.join("c"), FAR)), "{done:?}");
}

#[tokio::test]
async fn a_picture_nobody_asked_for_is_not_written_from_who_shares_nothing() {
    let tree = Tree::new("cadeia-sem-pedido");
    let (a, _b, _c) = chain(&tree.0).await;
    look(&a, |hub| {
        // Só ver: não há partilha de cópias.
        hub.peers.get_mut(ID).unwrap().node.view_only = true;
        hub.clip_news(ID, News::Picture(Picture::Arrived(png())));
    });
    sleep(Duration::from_millis(300)).await;
    assert_eq!(PASTED_IMAGES.with_borrow(Vec::len), 0);
}

/// A lista de um lote que responde a um pedido de `a`, entregue como se viesse de `b`.
fn files_arrive(hub: &mut Hub) {
    let list = br#"[{"path":"novo","size":0}]"#;
    let clip = Clip { batch: 7, entry: 0, dropped: false, carried: false, image: false };
    let notice = FileNotice { id: 1, size: list.len() as u64, clip: Some(clip), ..FileNotice::default() };
    let mut target = hub.peers[ID].clip.inbound.open(&notice).unwrap();
    target.write_at(list, 0).unwrap();
    target.finish().unwrap();
}

#[tokio::test]
async fn late_files_do_not_erase_a_newer_copy() {
    for newer in [false, true] {
        let tree = Tree::new(if newer { "ficheiros-nova" } else { "ficheiros-tarde" });
        let (a, mut b) = ready(&tree.0, ("send", "receive")).await;
        b.change(|node| (node.clipboard, node.clipboard_files) = (false, false));
        settle().await;
        PASTED_FILES.with_borrow_mut(Vec::clear);
        COPIED.set("antes".into());
        look(&a, |hub| hub.request_clipboard(ID));
        settle().await;
        if newer {
            COPIED.set("mais novo".into());
        }
        look(&a, files_arrive);
        sleep(Duration::from_millis(400)).await;
        assert_eq!(PASTED_FILES.with_borrow(Vec::len), usize::from(!newer));
    }
}
