use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::time::{Duration, sleep};

use super::*;

mod delay;
mod fatal;

const SEE: ViewRequest = ViewRequest { width: 1920, fps: 60, audio: false, height: 0, extend: false, pointer: false, projected: false };

/// Capturas de mentira: o teste escreve nelas e vê quais ainda estão abertas.
#[derive(Clone, Default)]
struct Studio(Arc<Mutex<Vec<(Key, UnboundedSender<Media>)>>>);

impl Studio {
    fn casts(&self) -> Arc<Casts> {
        let takes = self.0.clone();
        let source = move |key, output: Output, _| {
            takes.lock().unwrap().push((key, output.clone()));
            tokio::spawn(std::future::pending::<()>()).abort_handle()
        };
        Casts::with(Arc::new(Host::new("/nonexistent".into())), Box::new(source))
    }

    fn say(&self, take: usize, media: Media) {
        let _ = self.0.lock().unwrap()[take].1.send(media);
    }

    fn open(&self) -> Vec<bool> {
        self.0.lock().unwrap().iter().map(|(_, output)| !output.is_closed()).collect()
    }
}

/// O compasso de quem não tem canal: aqui escreve-se à mão.
fn idle() -> Arc<Pace> {
    Pace::new(crate::link::Set::new(true), crate::link::Session::Control)
}

fn image(key: bool, number: u8) -> Media {
    Media::Video { key, micros: number.into(), data: Arc::new(vec![number]) }
}

fn info(width: u32) -> Media {
    Media::Info { width, height: 1080 }
}

/// O que um dos que veem recebe; largá-lo é ir-se embora.
struct Seen(UnboundedReceiver<Media>, #[allow(dead_code)] crate::hub::Task);

fn sit(casts: &Arc<Casts>, request: ViewRequest, rate: u32) -> Seen {
    let (output, media) = unbounded_channel();
    let casts = casts.clone();
    Seen(media, crate::hub::Task::spawn(async move { casts.watch(request, rate, output, idle()).await }))
}

impl Seen {
    async fn all(&mut self) -> Vec<Media> {
        sleep(Duration::from_millis(1)).await;
        std::iter::from_fn(|| self.0.try_recv().ok()).collect()
    }
}

#[tokio::test(start_paused = true)]
async fn who_arrives_joins_without_a_second_encoder() {
    let studio = Studio::default();
    let casts = studio.casts();
    let mut a = sit(&casts, SEE, 20000);
    a.all().await;
    for media in [info(1920), image(true, 1), image(false, 2)] {
        studio.say(0, media);
    }
    assert_eq!(a.all().await, [info(1920), image(true, 1), image(false, 2)]);

    let mut b = sit(&casts, SEE, 20000);
    sleep(Duration::from_secs(1)).await;
    studio.say(0, image(false, 3));
    assert_eq!(b.all().await, [], "sem uma imagem completa não percebia esta");
    assert_eq!(a.all().await, [image(false, 3)], "quem já via não para enquanto a outra abre");
    assert_eq!(studio.open(), [true, true]);
    for media in [info(1920), image(true, 9)] {
        studio.say(1, media);
    }
    assert_eq!(b.all().await, [info(1920), image(true, 9)]);
    assert_eq!(a.all().await, [image(true, 9)], "o tamanho não mudou: não se repete");
    assert_eq!(studio.open(), [false, true], "fica uma só");

    drop(a);
    studio.say(1, image(false, 10));
    assert_eq!(b.all().await, [image(false, 10)]);
    drop(b);
    sleep(Duration::from_millis(1)).await;
    assert_eq!(studio.open(), [false, false], "sem ninguém a ver não se captura");
}

#[tokio::test(start_paused = true)]
async fn many_at_once_cost_one_restart() {
    let studio = Studio::default();
    let casts = studio.casts();
    let mut all: Vec<Seen> = (0..3).map(|_| sit(&casts, SEE, 20000)).collect();
    sleep(Duration::from_millis(1)).await;
    studio.say(0, image(true, 1));
    for one in &mut all {
        assert_eq!(one.all().await, [image(true, 1)]);
    }
    all.extend((0..3).map(|_| sit(&casts, SEE, 20000)));
    sleep(Duration::from_secs(3)).await;
    assert_eq!(studio.open(), [true, true]);
    // A imagem completa que o codificador faz de vez em quando também serve.
    studio.say(0, image(true, 2));
    assert_eq!(all[5].all().await, [image(true, 2)]);
}

#[tokio::test(start_paused = true)]
async fn another_quality_is_another_encoder_and_a_failure_ends_only_its_own() {
    let studio = Studio::default();
    let casts = studio.casts();
    let (mut fast, mut slow) = (sit(&casts, SEE, 20000), sit(&casts, SEE, 5000));
    sleep(Duration::from_millis(1)).await;
    assert_eq!(studio.open(), [true, true]);
    let first = studio.0.lock().unwrap().iter().position(|(key, _)| key.rate == 20000).unwrap();
    studio.say(first, Media::Problem("parou".into()));
    studio.0.lock().unwrap().remove(first);
    assert_eq!(fast.0.recv().await, Some(Media::Problem("parou".into())));
    assert_eq!(fast.0.recv().await, None, "quem via fica a saber que acabou");
    assert_eq!(slow.all().await, []);
    assert!(!slow.0.is_closed());
}
