use std::sync::mpsc;
use std::time::Duration;

use super::*;
use crate::link::Medium;
use crate::wire::frames::OFFER;

struct Nowhere;

impl Target for Nowhere {
    fn write_at(&mut self, _: &[u8], _: u64) -> std::io::Result<()> {
        Ok(())
    }
    fn finish(self: Box<Self>) -> std::io::Result<()> {
        Ok(())
    }
}

/// Um disco que só grava quando se deixa.
struct Stuck(mpsc::Receiver<()>, mpsc::Sender<std::thread::ThreadId>);

impl Target for Stuck {
    fn write_at(&mut self, _: &[u8], _: u64) -> std::io::Result<()> {
        let _ = self.0.recv();
        Ok(())
    }
    fn finish(self: Box<Self>) -> std::io::Result<()> {
        let _ = self.1.send(std::thread::current().id());
        Ok(())
    }
}

fn link() -> Arc<Link> {
    Link::new(Medium { kind: "network", name: "t".into() }, "t".into(), "t".into(), false)
}

fn offer(size: u64) -> Vec<u8> {
    encode(&FileNotice { id: 1, name: "f".into(), size, ..FileNotice::default() })
}

/// Blocos de um byte a meio do ficheiro não se guardam nem ocupam memória.
#[tokio::test]
async fn tiny_chunks_are_refused_before_the_end() {
    const SIZE: u64 = 1 << 20;
    let receiver = Receiver::inline(Set::new(false), Box::new(|_| Ok(Box::new(Nowhere) as Box<dyn Target>)));
    let link = link();
    let held = || receiver.core.now.lock().unwrap().as_ref().map(|(_, file)| file.received.len());
    receiver.receive(&link, OFFER, &offer(SIZE));
    for offset in 0..10_000 {
        receiver.receive(&link, CHUNK, &frames::chunk(1, offset, &[0]));
    }
    assert_eq!(held(), Some(0));
    receiver.receive(&link, CHUNK, &frames::chunk(1, 0, &[0; MIN]));
    receiver.receive(&link, CHUNK, &frames::chunk(1, SIZE - 1, &[0]));
    assert_eq!(held(), Some(2), "o bloco inteiro e o resto do fim do ficheiro contam");
}

#[tokio::test]
async fn a_stuck_disk_never_holds_the_caller() {
    let ((release, wait), (done, finished)) = (mpsc::channel(), mpsc::channel());
    let target = Mutex::new(Some(Stuck(wait, done)));
    let open: Open = Box::new(move |_| target.lock().unwrap().take().map(|disk| Box::new(disk) as Box<dyn Target>).ok_or_else(String::new));
    let receiver = Receiver::new(Set::new(false), open);
    let link = link();
    receiver.receive(&link, OFFER, &offer(MIN as u64));
    // Com o disco parado, isto voltava só depois de o libertar.
    receiver.receive(&link, CHUNK, &frames::chunk(1, 0, &[0; MIN]));
    assert!(finished.try_recv().is_err());
    release.send(()).unwrap();
    let thread = finished.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_ne!(thread, std::thread::current().id());
}
