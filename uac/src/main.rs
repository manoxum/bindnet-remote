//! `bindnet-uac.exe`: o serviço, o ajudante que ele lança no ecrã do UAC e o ligar e desligar.
//! Só no Windows. Ver docs/SoT/uac-control.md.
#![windows_subsystem = "windows"]

#[cfg(windows)]
mod windows;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    std::process::exit(windows::run(&arguments));
    #[cfg(not(windows))]
    {
        eprintln!("bindnet-uac só existe no Windows ({arguments:?})");
        std::process::exit(2);
    }
}
