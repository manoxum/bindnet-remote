//! `probe capture`, como SYSTEM na secretária «Winlogon»: espera pelo pedido e capta só a sua janela.
use std::time::{Duration, Instant};

use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, UOI_NAME};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

use super::report::line;
use super::system::{failed, from_wide};
use super::{Result, consent, service, window};

mod frames;

const WAIT: Duration = Duration::from_secs(90);
const CAPTURE: Duration = Duration::from_secs(15);

/// A secretária que recebe os gestos é a «Winlogon».
pub fn secure() -> bool {
    desktop().eq_ignore_ascii_case("Winlogon")
}

/// O nome da secretária que recebe os gestos.
pub fn desktop() -> String {
    let mut name = [0u16; 64];
    let mut needed = 0;
    // SAFETY: o tamanho declarado é o do tampão; a secretária fecha-se.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, 1);
        if desktop.is_null() {
            return "nenhuma".into();
        }
        let read = GetUserObjectInformationW(desktop, UOI_NAME, name.as_mut_ptr().cast(), size_of_val(&name) as u32, &mut needed);
        CloseDesktop(desktop);
        if read != 0 { from_wide(&name) } else { "desconhecida".into() }
    }
}

/// O que qualquer dos ensaios faz primeiro; devolve a sessão.
pub fn prepare() -> Result<u32> {
    // Se uma chamada do Windows encravar, o processo sai na mesma.
    std::thread::spawn(|| {
        std::thread::sleep(service::LONGEST);
        std::process::exit(1);
    });
    let mut session = 0;
    // SAFETY: antes de qualquer janela; `session` é nosso.
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            line(&failed("ligar os píxeis verdadeiros"));
        }
        if ProcessIdToSessionId(GetCurrentProcessId(), &mut session) == 0 {
            return Err(failed("saber a sessão"));
        }
    }
    Ok(session)
}

pub fn run() -> Result {
    let session = prepare()?;
    line(&format!("à espera do consent.exe na sessão {session}"));
    let started = Instant::now();
    let first = loop {
        if let Some(pid) = consent::named(session).into_iter().find(|pid| consent::genuine(*pid, session)) {
            break pid;
        }
        if started.elapsed() > WAIT {
            line("não apareceu nenhum consent.exe em 90 s");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let age = consent::age(first).map_or("?".into(), |age| age.to_string());
    line(&format!("consent.exe {first} visto, {age} ms depois de nascer"));
    frames::run(session)?;
    line(&format!("janelas visíveis no fim: {:?}", window::listed(&consent::named(session))));
    line("fim");
    Ok(())
}
