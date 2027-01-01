//! Ensaio da fase 0 de `docs/SoT/uac-view.md`: o GDI capta o pedido do UAC, na secretária
//! «Winlogon», a partir de um processo SYSTEM? Corre-se uma vez, à frente do Windows. Não é
//! distribuído. Só capta a janela do pedido, não injeta nada, não responde e não usa a rede.
#![cfg_attr(not(windows), allow(dead_code))]

mod pixels;
#[cfg(windows)]
mod windows;

fn main() {
    #[cfg(windows)]
    std::process::exit(windows::run(&std::env::args().skip(1).collect::<Vec<_>>()));
    #[cfg(not(windows))]
    {
        eprintln!("o ensaio do UAC só corre no Windows");
        std::process::exit(2);
    }
}
