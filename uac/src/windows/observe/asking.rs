//! Se o Windows, tal como está agora, só pode pedir «Sim» ou «Não» nesta sessão. Lê-se de novo de cada vez, nunca se
//! guarda, e o que não se conseguir ler conta como dúvida (`Asking::only_confirms`).
use bindnet_uac::Asking;
use windows_sys::Win32::Security::{
    GetTokenInformation, IsWellKnownSid, TOKEN_ELEVATION_TYPE, TOKEN_GROUPS, TokenElevationType, TokenElevationTypeLimited, TokenGroups,
    WinBuiltinAdministratorsSid,
};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::RemoteDesktop::{WTS_PROCESS_INFOW, WTSEnumerateProcessesExW, WTSFreeMemoryExW, WTSQueryUserToken, WTSTypeProcessInfoLevel0};

use crate::windows::system::{Handle, sid, user, wide};

const POLICY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";

/// Só o SYSTEM consegue saber quem tem a sessão; aos outros dá tudo em dúvida.
pub fn asks(session: u32) -> Asking {
    let mut token = std::ptr::null_mut();
    // SAFETY: o testemunho devolvido fecha-se.
    let token = (unsafe { WTSQueryUserToken(session, &mut token) } != 0).then(|| Handle(token));
    Asking {
        reduced: token.as_ref().and_then(reduced),
        others: token.as_ref().and_then(user).and_then(|owner| others(session, &owner)),
        behavior: policy("ConsentPromptBehaviorAdmin"),
        kind: policy("TypeOfAdminApprovalMode"),
    }
}

/// `None` se falta ou se não é um número.
fn policy(name: &str) -> Option<u32> {
    let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
    let (key, name) = (wide(POLICY), wide(name));
    // SAFETY: `size` é o tamanho de `value`.
    let read =
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut value).cast(), &mut size) };
    (read == 0).then_some(value)
}

/// Administradora, com o acesso reduzido. O tipo sozinho não chega: outros grupos também o dão, e a esses pede-se senha.
fn reduced(token: &Handle) -> Option<bool> {
    let (mut kind, mut size): (TOKEN_ELEVATION_TYPE, u32) = (0, 0);
    // SAFETY: o tamanho declarado é o de `kind`; o segundo tampão tem o tamanho que o Windows pediu e está alinhado.
    unsafe {
        if GetTokenInformation(token.0, TokenElevationType, (&raw mut kind).cast(), size_of_val(&kind) as u32, &mut size) == 0 {
            return None;
        }
        GetTokenInformation(token.0, TokenGroups, std::ptr::null_mut(), 0, &mut size);
        let mut buffer = vec![0u64; size.div_ceil(8) as usize];
        if size == 0 || GetTokenInformation(token.0, TokenGroups, buffer.as_mut_ptr().cast(), size, &mut size) == 0 {
            return None;
        }
        let groups = buffer.as_ptr().cast::<TOKEN_GROUPS>();
        let all =
            std::slice::from_raw_parts((&raw const (*groups).Groups).cast::<windows_sys::Win32::Security::SID_AND_ATTRIBUTES>(), (*groups).GroupCount as usize);
        Some(kind == TokenElevationTypeLimited && all.iter().any(|one| IsWellKnownSid(one.Sid, WinBuiltinAdministratorsSid) != 0))
    }
}

/// Há aqui programas de outra pessoa: um pedido deles pedia senha, e o Windows não diz de quem é cada pedido.
fn others(session: u32, owner: &str) -> Option<bool> {
    let (mut level, mut list, mut count) = (0, std::ptr::null_mut(), 0);
    // SAFETY: o Windows devolve `count` estruturas deste nível, que se libertam depois de lidas.
    unsafe {
        if WTSEnumerateProcessesExW(std::ptr::null_mut(), &mut level, session, &mut list, &mut count) == 0 {
            return None;
        }
        let all = std::slice::from_raw_parts(list.cast::<WTS_PROCESS_INFOW>(), count as usize);
        // Os do próprio Windows na sessão (ecrã e letras) não pedem nada a ninguém.
        let ours = |sid: &str| sid == owner || sid == "S-1-5-18" || sid.starts_with("S-1-5-90-0-") || sid.starts_with("S-1-5-96-0-");
        // Sem dono conhecido conta como de outra pessoa.
        let others = all.iter().any(|one| one.pUserSid.is_null() || !sid(one.pUserSid).is_some_and(|sid| ours(&sid)));
        WTSFreeMemoryExW(WTSTypeProcessInfoLevel0, list.cast(), count);
        Some(others)
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Security::TOKEN_QUERY;
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, OpenProcessToken};

    use super::*;

    /// Só lê: quem corre os testes não é SYSTEM, e por isso fica tudo em dúvida.
    #[test]
    fn without_system_it_is_in_doubt_but_what_is_read_makes_sense() {
        let (mut token, mut session) = (std::ptr::null_mut(), 0);
        // SAFETY: este processo; o testemunho fecha-se.
        let token = unsafe {
            ProcessIdToSessionId(GetCurrentProcessId(), &mut session);
            assert_ne!(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token), 0);
            Handle(token)
        };
        assert!(reduced(&token).is_some());
        let owner = user(&token).unwrap();
        assert!(owner.starts_with("S-1-5-"));
        let started = std::time::Instant::now();
        assert!(others(session, &owner).is_some());
        println!("programas da sessão vistos em {:?}", started.elapsed());
        assert!(!asks(u32::MAX).only_confirms());
        assert_eq!(policy("Isto não existe"), None);
    }
}
