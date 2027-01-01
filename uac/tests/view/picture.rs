//! A imagem chega igual, só se mostra inteira, e pedaços estragados acabam com ela.
use super::*;

/// Um pedido parecido com os verdadeiros: fundo liso, uma faixa, e «letras» que dependem de `name`.
pub fn prompt(width: usize, height: usize, name: u8) -> Picture {
    let pixel = |at: usize| {
        let (x, y) = (at % width, at / width);
        let letter = (20..36).contains(&y) && (10..150).contains(&x) && (x * 7 + y * 3 + usize::from(name) * x) % 5 < 2;
        if letter {
            [x as u8, y as u8, name, 0]
        } else if y < 12 {
            [180, 90, 20, 0]
        } else {
            [43, 43, 43, 0]
        }
    };
    Picture::captured(width, height, &(0..width * height).flat_map(pixel).collect::<Vec<_>>()).unwrap()
}

/// Entrega tudo e devolve o último resultado.
pub fn give(board: &mut Board, pieces: &[Vec<u8>]) -> Result<Seen, Refused> {
    pieces.iter().try_fold(Seen::Nothing, |_, piece| board.take(piece))
}

#[test]
fn it_arrives_the_same_in_every_size() {
    for (width, height) in [(456, 376), (64, 64), (65, 129), (20, 14), (912, 752), (MAX_SIDE, 70)] {
        let picture = prompt(width, height, 3);
        let pieces = whole(1, &picture);
        assert!(pieces.iter().all(|piece| piece.len() <= MAX_PIECE));
        let mut board = Board::default();
        assert_eq!(give(&mut board, &pieces), Ok(Seen::Picture(1)), "{width}x{height}");
        assert_eq!(board.picture(), Some(&picture), "{width}x{height}");
    }
}

/// O pior que há para comprimir: nenhum píxel igual ao vizinho nem ao de cima.
#[test]
fn noise_still_fits_and_arrives() {
    let mut seed = 7u32;
    let noise: Vec<u8> = (0..300 * 200 * 4)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as u8
        })
        .collect();
    let picture = Picture::captured(300, 200, &noise).unwrap();
    let pieces = whole(1, &picture);
    assert!(pieces.iter().all(|piece| piece.len() <= MAX_PIECE));
    let mut board = Board::default();
    assert_eq!(give(&mut board, &pieces), Ok(Seen::Picture(1)));
    assert_eq!(board.picture(), Some(&picture));
}

#[test]
fn a_capture_that_failed_is_not_a_picture() {
    assert!(Picture::captured(8, 8, &[0; 256]).is_none(), "toda da mesma cor");
    assert!(Picture::captured(8, 8, &[1; 255]).is_none());
    assert!(Picture::captured(0, 8, &[]).is_none());
    assert!(Picture::captured(MAX_SIDE + 1, 1, &vec![3; (MAX_SIDE + 1) * 4]).is_none());
}

#[test]
fn a_picture_missing_something_is_never_shown() {
    let pieces = whole(1, &prompt(456, 376, 3));
    let (begin, end) = (&pieces[..1], &pieces[pieces.len() - 1..]);
    let tries: [(&str, Vec<Vec<u8>>); 6] = [
        ("sem os quadrados", [begin, end].concat()),
        ("sem o princípio", pieces[1..].to_vec()),
        ("um quadrado repetido", [begin, &pieces[1..2], &pieces[1..2]].concat()),
        ("outro número", whole(2, &prompt(456, 376, 3))),
        ("dois princípios", [begin, begin].concat()),
        ("cortado", [begin, &[pieces[1][..pieces[1].len() - 1].to_vec()]].concat()),
    ];
    for (what, pieces) in tries {
        let mut board = Board::default();
        assert_eq!(give(&mut board, &pieces), Err(Refused::Malformed), "{what}");
        assert_eq!(board.picture(), None, "{what}");
    }
}

/// Bytes ao acaso e pedaços mexidos: recusa-se ou aceita-se, mas nunca rebenta nem cresce sem limite.
#[test]
fn nothing_received_can_break_it() {
    let good = whole(1, &prompt(200, 130, 9));
    let mut seed = 99u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) as usize
    };
    for _ in 0..20_000 {
        let mut board = Board::default();
        let mut pieces = good.clone();
        for _ in 0..1 + next() % 3 {
            let piece = next() % pieces.len();
            let at = next() % pieces[piece].len();
            pieces[piece][at] = next() as u8;
        }
        if let Ok(Seen::Picture(_)) = give(&mut board, &pieces) {
            assert!(board.picture().is_some_and(|picture| picture.pixels().len() == picture.size().0 * picture.size().1));
        }
    }
}
