use super::*;

#[derive(Clone)]
struct Says(Arc<std::sync::atomic::AtomicU64>);

impl Controller for Says {
    fn on_congestion_event(&mut self, _: Instant, _: Instant, _: bool, _: u64) {}
    fn on_mtu_update(&mut self, _: u16) {}
    fn window(&self) -> u64 {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(self.clone())
    }
    fn initial_window(&self) -> u64 {
        0
    }
    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

#[test]
fn a_probe_halves_the_window_and_a_lasting_drop_is_obeyed() {
    let (window, start) = (Arc::new(std::sync::atomic::AtomicU64::new(100_000)), Instant::now());
    let mut eased = Eased { inner: Box::new(Says(window.clone())), usual: 0, window: 0, mtu: 1200, low: None };
    let mut at = |ms, bytes| {
        window.store(bytes, std::sync::atomic::Ordering::Relaxed);
        eased.on_sent(start + Duration::from_millis(ms), 0, 0);
        eased.window()
    };
    assert_eq!((at(0, 100_000), at(10, 4_800), at(200, 4_800), at(210, 90_000)), (100_000, 50_000, 50_000, 90_000));
    assert_eq!((at(300, 4_800), at(900, 4_800)), (45_000, 4_800));
    // Uma rede que só leva isto não fica com mais.
    assert_eq!((at(910, 9_000), at(920, 4_800)), (9_000, 4_800));
}
