//! Pedem uma placa gráfica: correm-se à mão e cada um sozinho, porque um mantém o COM de que o outro
//! depende: `cargo test -- --ignored pile_up --nocapture` e o mesmo com `closed_captures`.
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, D3D11_TEXTURE2D_DESC};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{DXGI_MEMORY_SEGMENT_GROUP, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIDevice};

use super::super::{capture::Capture, device};
use super::*;

const SHAPE: Shape = Shape { size: (1920, 1080), fps: 60, rate: 20000 };

/// A memória da placa que este processo ocupa, a própria e a partilhada, em MB.
fn card_memory(card: &ID3D11Device) -> u64 {
    // SAFETY: interfaces do próprio dispositivo e uma estrutura local.
    unsafe {
        let adapter: IDXGIAdapter3 = card.cast::<IDXGIDevice>().unwrap().GetAdapter().unwrap().cast().unwrap();
        let used = |group| {
            let mut about = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP(group), &mut about).unwrap();
            about.CurrentUsage >> 20
        };
        used(0) + used(1)
    }
}

fn picture(card: &ID3D11Device) -> ID3D11Texture2D {
    let about = D3D11_TEXTURE2D_DESC {
        Width: SHAPE.size.0,
        Height: SHAPE.size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    };
    let mut made = None;
    // SAFETY: descrição completa e ponteiro de saída local.
    unsafe { card.CreateTexture2D(&about, None, Some(&mut made)).unwrap() };
    made.unwrap()
}

/// Cada mudança de qualidade abre outra captura: o que a anterior ocupava tem de voltar.
#[test]
#[ignore]
fn closed_encoders_do_not_pile_up_on_the_card() {
    let _runtime = device::Runtime::start().unwrap();
    let (watcher, _context) = device::create().unwrap();
    let mut used = Vec::new();
    for round in 0..20 {
        let (card, context) = device::create().unwrap();
        let mut encoder = Encoder::open(&card, &context, SHAPE).unwrap();
        assert!(encoder.on_card(), "sem codificador na placa não há o que medir");
        let picture = picture(&card);
        for number in 0..10 {
            encoder.encode(&picture, number * 16_667).unwrap();
        }
        let closing = Instant::now();
        drop(encoder);
        let closed = closing.elapsed();
        drop((picture, context, card));
        used.push(card_memory(&watcher));
        println!("{round}: {} MB, fechado em {} ms", used[round], closed.as_millis());
    }
    assert!(used[19] < used[4] + 64, "sobe a cada abertura: {used:?}");
}

/// Cada captura vive no seu fio, como em `run`. Não guarda a queda que o `KEEP_COM` evita: sem ele este
/// teste também passa; ela só se viu num programa à parte, a converter e a codificar imagens.
#[test]
#[ignore]
fn closed_captures_do_not_bring_the_program_down() {
    for round in 0..20 {
        std::thread::spawn(|| {
            let _runtime = device::Runtime::start().unwrap();
            let (card, context) = device::create().unwrap();
            let _encoder = Encoder::open(&card, &context, SHAPE).unwrap();
            let mut capture = Capture::start(&card, "screen", true).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
            let _ = capture.newest().unwrap();
        })
        .join()
        .unwrap();
        println!("{round}: fechada");
    }
}
