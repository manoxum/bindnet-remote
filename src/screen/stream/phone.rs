use tokio::sync::mpsc::unbounded_channel;

use crate::screen::{Media, record, viewer};
use crate::wire::frames::{self, VIDEO, VIEW_INFO};
use crate::wire::messages::{ViewInfo, ViewRequest, encode};

pub(super) fn info(media: Media) -> Vec<u8> {
    encode(&match media {
        Media::Info { width, height } => ViewInfo { width, height, ..ViewInfo::default() },
        Media::Problem(error) => ViewInfo { error, ..ViewInfo::default() },
        Media::Cursor(name) => ViewInfo { cursor: name.into(), ..ViewInfo::default() },
        _ => ViewInfo::default(),
    })
}

/// Mostra um celular ligado por adb numa janela deste computador.
pub async fn show_phone(serial: String, request: ViewRequest, window: viewer::Screen) {
    let (output, mut media) = unbounded_channel();
    let show = async {
        while let Some(media) = media.recv().await {
            match media {
                Media::Video { key, micros, data } => window.send(VIDEO, &frames::video(key, micros, &data)),
                media => window.send(VIEW_INFO, &info(media)),
            }
        }
    };
    tokio::join!(record(serial, request, output), show);
}
