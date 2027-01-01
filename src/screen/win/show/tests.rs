//! As contas da janela; nenhuma abre janelas.
use super::image::place::{fit, place};
use super::link::Target;
use super::notes::wall::visible;
use super::reading::unit;

#[test]
fn the_address_says_title_and_monitor() {
    let target = Target::parse("http://127.0.0.1:4000/#abc/%E2%81%A3Sala%20%2F%201/project/%44%49SPLAY2").unwrap();
    assert_eq!((target.title.as_str(), target.monitor.as_str()), ("\u{2063}Sala / 1", "DISPLAY2"));
    assert!(Target::parse("http://127.0.0.1:4000/#abc/%E2").is_none());
    assert!(Target::parse("http://127.0.0.1:4000/").is_none());
}

#[test]
fn the_image_fits_without_distortion() {
    assert_eq!(fit((1280, 720), (1920, 1080)), [0, 0, 1920, 1080]);
    assert_eq!(fit((1600, 1200), (1920, 1080)), [240, 0, 1440, 1080]);
    assert_eq!(fit((1920, 1080), (1920, 1200)), [0, 60, 1920, 1080]);
}

#[test]
fn the_pointer_counts_inside_the_image() {
    assert_eq!(place((240, 0), (1600, 1200), (1920, 1080)), Some([0, 0]));
    assert_eq!(place((960, 540), (1600, 1200), (1920, 1080)), Some([32768, 32768]));
    assert_eq!(place((0, 2000), (1600, 1200), (1920, 1080)), Some([0, 65535]));
    assert_eq!(place((5, 5), (0, 0), (1920, 1080)), None);
}

#[test]
fn a_video_frame_has_flag_moment_and_unit() {
    let read = unit(&[1, 0, 0, 0, 0, 0, 0, 1, 0, 9, 9]).unwrap();
    assert!(read.key && read.micros == 256 && read.data == [9, 9]);
    assert!(unit(&[1, 0, 0, 0, 0, 0, 0, 1, 0]).is_none());
    assert!(unit(&[1, 0]).is_none());
}

#[test]
fn a_name_from_outside_shows_only_what_is_seen() {
    assert_eq!(visible("\u{2063}Sala\u{202e} 1\n"), "Sala 1");
    assert_eq!(visible(&"á".repeat(90)).chars().count(), 40);
}
