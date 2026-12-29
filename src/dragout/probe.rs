//! O ensaio: arrasta um ficheiro temporário para uma janela do Explorador aberta numa pasta nova,
//! confirma que lá chegou, escreve cada passo no relatório e desfaz o que criou.
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

use super::{explorer, pointer, source};

const CONTENT: &str = "ensaio do arrasto do Bindnet\n";
const NAME: &str = "bindnet-ensaio.txt";
/// Se o arrasto ficar preso, larga-se o botão e sai-se.
const LONGEST: Duration = Duration::from_secs(45);

pub fn run(report: &Path) -> Result<()> {
    let mut file = File::create_new(report).context("o relatório não se criou (já existe um ficheiro com esse nome?)")?;
    // Linha a linha para o disco: se isto rebentar, fica até onde chegou.
    let mut step = move |line: &str| {
        let _ = writeln!(file, "{line}").and_then(|()| file.sync_data());
    };
    // SAFETY: antes de qualquer janela, para as posições virem em píxeis do ecrã.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let cursor = pointer::position();
    // Com `panic = "abort"` o `Drop` não corre: o botão larga-se aqui.
    let report_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        pointer::release();
        report_panic(info);
    }));
    std::thread::spawn(move || {
        std::thread::sleep(LONGEST);
        pointer::release();
        pointer::put_back(cursor);
        std::process::exit(2);
    });
    step("ensaio do arrasto: não mexer no rato nem no teclado durante uns segundos");
    let base = std::env::temp_dir().join(format!("bindnet-arrasto-{}", std::process::id()));
    // Só se apaga a pasta que nasceu aqui: se já existisse, não é nossa.
    std::fs::create_dir(&base).context("a pasta temporária do ensaio não se criou")?;
    let outcome = attempt(&base, &mut step);
    pointer::release();
    pointer::put_back(cursor);
    step("botão largado e cursor reposto");
    // O Explorador demora um instante a soltar a pasta depois de fechar.
    let cleaned = (0..20).any(|_| {
        std::thread::sleep(Duration::from_millis(200));
        std::fs::remove_dir_all(&base).is_ok() || !base.exists()
    });
    step(if cleaned { "pasta temporária apagada" } else { "a pasta temporária não se apagou: ficou na pasta temporária do sistema" });
    match &outcome {
        Ok(()) => step("RESULTADO: APROVADO"),
        Err(problem) => step(&format!("RESULTADO: FALHOU ({problem:#})")),
    }
    outcome
}

fn attempt(base: &Path, step: &mut dyn FnMut(&str)) -> Result<()> {
    let unique = format!("bindnet-destino-{}", std::process::id());
    let (origin, target): (PathBuf, PathBuf) = (base.join("origem"), base.join(unique));
    std::fs::create_dir(&origin)?;
    std::fs::create_dir(&target)?;
    let original = origin.join(NAME);
    std::fs::write(&original, CONTENT)?;
    step("ficheiro e pastas temporárias criados");
    // SAFETY: neste fio, antes de qualquer pedido ao OLE, e desfeito no fim.
    unsafe { OleInitialize(None) }.context("o OLE não ligou")?;
    let result = into_explorer(&original, &target, step);
    // SAFETY: par do de cima.
    unsafe { OleUninitialize() };
    result
}

fn into_explorer(original: &Path, target: &Path, step: &mut dyn FnMut(&str)) -> Result<()> {
    let window = explorer::open(target).context("a janela do Explorador não apareceu em 10 s")?;
    step("janela do Explorador aberta");
    let result = onto(window, original, target, step);
    explorer::close(window);
    step("janela do Explorador fechada");
    result
}

fn onto(window: windows_sys::Win32::Foundation::HWND, original: &Path, target: &Path, step: &mut dyn FnMut(&str)) -> Result<()> {
    let to = explorer::place(window).context("a janela do Explorador não ficou visível no sítio esperado")?;
    let area = explorer::work_area();
    let from = (area.left + (area.right - area.left) / 4, area.top + (area.bottom - area.top) / 2);
    step(&format!("arrastar de {from:?} para {to:?}"));
    let copied = source::drag(&[original.to_path_buf()], from, to, step).map_err(anyhow::Error::msg)?;
    let arrived = target.join(NAME);
    let there = (0..50).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        std::fs::read_to_string(&arrived).is_ok_and(|text| text == CONTENT)
    });
    if !there {
        bail!("o ficheiro não apareceu na pasta (o arrasto disse copiado: {copied})");
    }
    step("o ficheiro apareceu na pasta, com o conteúdo certo");
    if !original.exists() {
        bail!("o original desapareceu: houve um mover em vez de copiar");
    }
    step("o original continua no sítio (cópia, não mover)");
    Ok(())
}
