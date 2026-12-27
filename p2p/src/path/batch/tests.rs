use super::*;

/// Sem rota por um instante (a mudar de rede), os envios seguintes continuam juntos.
#[tokio::test]
async fn a_passing_error_does_not_end_batching() {
    let from = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let batch = Batch::new(&from);
    let most = batch.most();
    from.writable().await.unwrap();
    // Uma placa local não chega a um endereço de fora.
    let problem = batch.send(&from, &[1; 2400], Some(1200), Some("192.0.2.1:9".parse().unwrap())).unwrap_err();
    assert_eq!((batch.most(), system::unable(&problem)), (most, false), "{problem}");
    assert!(most > 1, "este sistema não envia juntos: nada se provou");
}

#[tokio::test]
async fn packets_sent_together_arrive_apart() {
    let (from, to) = (UdpSocket::bind("127.0.0.1:0").await.unwrap(), UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let (target, data): (_, Vec<u8>) = (to.local_addr().unwrap(), (0..2500u32).map(|n| n as u8).collect());
    let batch = Batch::new(&from);
    for (most, connected) in [(batch.most(), false), (1, false), (batch.most(), true)] {
        batch.0.store(most, Ordering::Relaxed);
        if connected {
            from.connect(target).await.unwrap();
        }
        from.writable().await.unwrap();
        batch.send(&from, &data, Some(1200), (!connected).then_some(target)).unwrap();
        let mut buffer = [0; 4000];
        for part in data.chunks(1200) {
            let size = to.recv(&mut buffer).await.unwrap();
            assert_eq!(&buffer[..size], part);
        }
    }
}
