//! Uma imagem copiada cola-se no outro computador, e não volta.
use super::*;
use crate::clipboard::PASTED;
use crate::clipboard::image::{COPIED_IMAGE, MAX_IMAGE, PASTED_IMAGES, valid};
use crate::hub::Hub;
use crate::hub::clipboard::News;
use crate::hub::clipboard::image::Picture;
use crate::wire::frames::CLIPBOARD;

/// Cabeçalho de um PNG de `width` por `height`, com enchimento de vários blocos.
pub(super) fn png(width: u32, height: u32) -> Vec<u8> {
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

fn look(computer: &Computer, then: impl FnOnce(&mut Hub) + Send + 'static) {
    let _ = computer.events.send(Event::Look(Box::new(then)));
}

/// A resposta do outro, com o que ele tinha antes: um texto e uma imagem, cada um a um pedido.
async fn old_answers(a: &Computer, meanwhile: impl Fn()) -> (usize, usize) {
    for picture in [false, true] {
        look(a, |hub| hub.request_clipboard(ID));
        settle().await;
        meanwhile();
        look(a, move |hub| match picture {
            true => hub.clip_news(ID, News::Picture(Picture::Arrived(png(10, 10)))),
            false => hub.frame(ID, CLIPBOARD, b"velho".to_vec()),
        });
        settle().await;
    }
    (PASTED.with_borrow(Vec::len), arrived().await)
}

/// `b` não responde: as respostas são as que o teste entrega.
async fn silent(dir: &Path) -> (Computer, Computer) {
    let (a, mut b) = ready(dir, ("send", "receive")).await;
    b.change(|node| (node.clipboard, node.clipboard_files) = (false, false));
    settle().await;
    (a, b)
}

#[tokio::test]
async fn an_answer_is_written_if_nothing_was_copied_meanwhile() {
    let tree = Tree::new("resposta");
    let (a, _b) = silent(&tree.0).await;
    COPIED_IMAGE.set(png(800, 600));
    assert_eq!(old_answers(&a, || {}).await, (1, 1));
}

#[tokio::test]
async fn an_answer_does_not_erase_a_newer_screenshot() {
    let tree = Tree::new("captura-nova");
    let (a, _b) = silent(&tree.0).await;
    COPIED_IMAGE.set(png(800, 600));
    let next = std::cell::Cell::new(801);
    let screenshot = || {
        next.set(next.get() + 1);
        COPIED_IMAGE.set(png(next.get(), 600));
    };
    assert_eq!(old_answers(&a, screenshot).await, (0, 0));
}

#[tokio::test]
async fn an_answer_older_than_the_image_being_sent_is_dropped() {
    let tree = Tree::new("a-caminho");
    let (a, _b) = silent(&tree.0).await;
    for sent_first in [true, false] {
        // Tudo de uma vez: o envio ainda não andou quando a resposta chega.
        look(&a, move |hub| {
            let send = |hub: &mut Hub| hub.clip_news(ID, News::Picture(Picture::Local(png(640, 480).into(), u64::from(sent_first))));
            if sent_first {
                send(hub);
            }
            hub.request_clipboard(ID);
            if !sent_first {
                send(hub);
            }
            hub.frame(ID, CLIPBOARD, b"velho".to_vec());
        });
        settle().await;
    }
    assert_eq!(PASTED.with_borrow(Vec::len), 0);
}
