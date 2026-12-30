//! Uma imagem copiada cola-se no outro computador, e não volta.
use super::*;
use crate::clipboard::image::{COPIED_IMAGE, MAX_IMAGE, PASTED_IMAGES, valid};

/// Cabeçalho de um PNG de `width` por `height`, com enchimento de vários blocos.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    data.extend(width.to_be_bytes());
    data.extend(height.to_be_bytes());
    data.extend(big());
    data
}

async fn arrived() -> usize {
    for _ in 0..50 {
        sleep(Duration::from_millis(20)).await;
    }
    PASTED_IMAGES.with_borrow(Vec::len)
}

#[tokio::test]
async fn a_screenshot_crosses_once_and_does_not_come_back() {
    let tree = Tree::new("imagem");
    let (a, _b) = ready(&tree.0, ("send", "receive")).await;
    COPIED_IMAGE.set(png(1920, 1080));
    cross(&a);
    assert_eq!(arrived().await, 1);
    assert_eq!(PASTED_IMAGES.with_borrow(|all| all[0].clone()), png(1920, 1080));
    a.input(Input::Motion(-400.0, 0.0));
    assert_eq!(arrived().await, 1, "ao voltar não a traz outra vez");
    cross(&a);
    assert_eq!(arrived().await, 1, "a mesma imagem não se repete nem volta");
}

#[test]
fn only_a_reasonable_png_is_an_image() {
    assert!(valid(&png(3840, 2160)));
    assert!(!valid(&png(0, 10)) && !valid(&png(100_000, 100_000)) && !valid(b"GIF89a") && !valid(b""));
    let mut huge = png(10, 10);
    huge.resize(MAX_IMAGE + 1, 0);
    assert!(!valid(&huge));
}

#[tokio::test]
async fn the_text_switch_also_covers_images() {
    let tree = Tree::new("imagem-desligada");
    let (mut a, mut b) = ready(&tree.0, ("send", "receive")).await;
    b.change(|node| node.clipboard = false);
    settle().await;
    COPIED_IMAGE.set(png(800, 600));
    cross(&a);
    assert_eq!(arrived().await, 0, "quem recebe tem-na desligada");
    a.input(Input::Motion(-400.0, 0.0));
    b.change(|node| node.clipboard = true);
    a.change(|node| node.clipboard = false);
    settle().await;
    cross(&a);
    assert_eq!(arrived().await, 0, "quem envia tem-na desligada");
}
