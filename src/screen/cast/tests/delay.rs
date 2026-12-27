use super::*;

/// Antes, a captura escrevia no canal de quem vê; agora passa pela plateia. O que custa essa passagem.
#[tokio::test]
#[ignore = "medição, não ensaio"]
async fn picture_delay() {
    let studio = Studio::default();
    let casts = studio.casts();
    let data = Arc::new(vec![7u8; 120 << 10]);
    for people in [0, 1, 3] {
        let mut seats: Vec<Seen> = (0..people).map(|_| sit(&casts, SEE, 20000)).collect();
        let (direct, mut alone) = unbounded_channel();
        sleep(Duration::from_millis(20)).await;
        let mut took = vec![];
        for micros in 0..20_000 {
            let start = std::time::Instant::now();
            let image = Media::Video { key: true, micros, data: data.clone() };
            if people == 0 {
                direct.send(image).unwrap();
                alone.recv().await.unwrap();
            } else {
                let last = studio.0.lock().unwrap().len() - 1;
                studio.say(last, image);
                for seat in &mut seats {
                    seat.0.recv().await.unwrap();
                }
            }
            took.push(start.elapsed().as_nanos() as f64 / 1e3);
        }
        took.sort_by(f64::total_cmp);
        println!("{people} na plateia (0 = direto): mediana {:.1} us, p95 {:.1} us", took[10_000], took[19_000]);
    }
}
