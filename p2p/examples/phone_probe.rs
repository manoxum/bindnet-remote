//! Ensaio do lado do telefone contra o backend: liga-se ao endereço dado e escreve a porta local.
//! Uso: phone_probe <ip:porta> <chave em hex ou -> <apresentação JSON>
use std::sync::Arc;

use bindnet_p2p::phone::{State, Target, run};
use tokio::sync::watch;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let key = (0..args[1].len() / 2).map(|at| u8::from_str_radix(&args[1][2 * at..2 * at + 2], 16).unwrap()).collect();
    let target = Target { address: args[0].parse().unwrap(), stun: String::new(), key, hello: args[2].clone(), port: 0 };
    let (state, mut watching) = watch::channel(State::default());
    tokio::spawn(run(target, Box::new(|_| true), Arc::new(state)));
    let mut shown = false;
    while watching.changed().await.is_ok() {
        let now = watching.borrow().clone();
        if let Some(problem) = now.ended {
            println!("fim {problem}");
            return;
        }
        if let (false, Some(door)) = (shown, now.door) {
            shown = true;
            let token: String = door.token.iter().map(|byte| format!("{byte:02x}")).collect();
            println!("porta {} {token}", door.port);
        }
    }
}
