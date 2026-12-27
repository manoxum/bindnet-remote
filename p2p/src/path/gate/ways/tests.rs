use tokio::time::advance;

use super::*;

fn at(port: u16) -> SocketAddr {
    ([192, 0, 2, 1], port).into()
}

/// Uma volta inteira: cada caminho responde ao fim do seu tempo, em milissegundos.
async fn turn(ways: &mut Ways, answers: &[(u16, u64)]) -> bool {
    let (number, _) = ways.ask();
    let mut passed = 0;
    for (port, ms) in answers {
        advance(Duration::from_millis(ms - passed)).await;
        passed = *ms;
        ways.answered(at(*port), number);
    }
    ways.review()
}

fn met(going: u16) -> Ways {
    let mut ways = Ways::new(vec![at(1), at(2), at(3)]);
    assert!(ways.prove(at(1)) && ways.prove(at(2)));
    ways.go(at(going));
    ways
}

#[tokio::test(start_paused = true)]
async fn the_fastest_is_chosen_and_not_the_first_to_open() {
    let mut ways = Ways::new(vec![at(1), at(2)]);
    let (first, _) = ways.ask();
    advance(Duration::from_millis(48)).await;
    ways.answered(at(1), first);
    // O segundo só abriu na volta seguinte, mas é mais curto.
    let (second, _) = ways.ask();
    advance(Duration::from_millis(9)).await;
    ways.answered(at(2), second);
    assert_eq!(ways.fastest(&[]), Some(at(2)));
    assert_eq!((ways.fastest(&[at(2)]), ways.fastest(&[at(1), at(2)])), (Some(at(1)), None));
}

#[tokio::test(start_paused = true)]
async fn a_better_way_has_to_win_several_times_in_a_row() {
    let mut ways = met(1);
    let better = [(2, 8), (1, 40)];
    assert!(turn(&mut ways, &better).await && turn(&mut ways, &better).await);
    assert!(!turn(&mut ways, &[(1, 20), (2, 20)]).await, "uma volta igual recomeça a conta");
    assert!(turn(&mut ways, &better).await && turn(&mut ways, &better).await);
    assert_eq!(ways.going(), Some(at(1)));
    turn(&mut ways, &better).await;
    assert_eq!(ways.going(), Some(at(2)));
    // Uma diferença que não se sente não faz mudar outra vez.
    for _ in 0..9 {
        turn(&mut ways, &[(1, 9), (2, 10)]).await;
    }
    assert_eq!(ways.going(), Some(at(2)));
}

#[tokio::test(start_paused = true)]
async fn a_silent_way_is_left_and_nobody_new_comes_in_after_the_meeting() {
    let mut ways = met(1);
    turn(&mut ways, &[(2, 30)]).await;
    assert_eq!(ways.going(), Some(at(1)));
    turn(&mut ways, &[(2, 30)]).await;
    assert_eq!(ways.going(), Some(at(2)));
    assert!(!ways.prove(at(9)) && !ways.knows(at(9)), "um pacote repetido de outro sítio não abre caminho");
    assert!(ways.knows(at(3)) && !ways.proved(at(3)));
    assert_eq!(ways.ask().1, [at(1), at(2)], "só a quem já provou");
}
