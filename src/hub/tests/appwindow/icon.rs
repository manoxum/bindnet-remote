//! O ícone do visor: o do Bindnet ao abrir, e o da aplicação de origem, com ele, quando chega.
use super::*;

#[tokio::test(start_paused = true)]
async fn the_viewer_gets_the_bindnet_icon_and_then_the_source_one() {
    let (a, b) = entered().await;
    drop_window(&b, Side::Left);
    settle().await;
    let mut shown = viewer(&a).await;
    let icons: Vec<String> = infos(&mut shown).into_iter().filter(|info| info.contains("data:image/png")).collect();
    assert!(icons.len() == 2 && icons[0] != icons[1], "{}", icons.len());
}
