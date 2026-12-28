// Ciclo das imagens. Derivado do IddSampleDriver da Microsoft (MS-PL).
#include "swapchain.h"

using Microsoft::WRL::ComPtr;

SwapChainProcessor::SwapChainProcessor(IDDCX_SWAPCHAIN swapChain, LUID renderAdapter, HANDLE newFrame)
    : m_swapChain(swapChain), m_renderAdapter(renderAdapter), m_newFrame(newFrame)
{
    m_stop.Attach(CreateEventW(nullptr, TRUE, FALSE, nullptr));
    m_thread = CreateThread(nullptr, 0, ThreadMain, this, 0, nullptr);
}

SwapChainProcessor::~SwapChainProcessor()
{
    SetEvent(m_stop.Get());
    if (m_thread)
    {
        WaitForSingleObject(m_thread, INFINITE);
        CloseHandle(m_thread);
    }
}

DWORD CALLBACK SwapChainProcessor::ThreadMain(LPVOID self)
{
    static_cast<SwapChainProcessor*>(self)->Run();
    return 0;
}

void SwapChainProcessor::Run()
{
    DWORD task = 0;
    HANDLE priority = AvSetMmThreadCharacteristicsW(L"Distribution", &task);
    if (SUCCEEDED(AttachDevice()))
    {
        Loop();
    }
    // Apagar a swapchain faz o Windows dar outra, se ainda for precisa.
    WdfObjectDelete(reinterpret_cast<WDFOBJECT>(m_swapChain));
    if (priority)
    {
        AvRevertMmThreadCharacteristics(priority);
    }
}

// O dispositivo D3D tem de ser o da placa que desenha este monitor.
HRESULT SwapChainProcessor::AttachDevice()
{
    ComPtr<IDXGIFactory5> factory;
    ComPtr<IDXGIAdapter1> adapter;
    HRESULT hr = CreateDXGIFactory2(0, IID_PPV_ARGS(&factory));
    if (SUCCEEDED(hr))
    {
        hr = factory->EnumAdapterByLuid(m_renderAdapter, IID_PPV_ARGS(&adapter));
    }
    if (SUCCEEDED(hr))
    {
        hr = D3D11CreateDevice(adapter.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr, D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0,
                               D3D11_SDK_VERSION, &m_device, nullptr, nullptr);
    }
    ComPtr<IDXGIDevice> dxgi;
    if (SUCCEEDED(hr))
    {
        hr = m_device.As(&dxgi);
    }
    if (FAILED(hr))
    {
        return hr;
    }
    IDARG_IN_SWAPCHAINSETDEVICE setDevice = {};
    setDevice.pDevice = dxgi.Get();
    return IddCxSwapChainSetDevice(m_swapChain, &setDevice);
}

void SwapChainProcessor::Loop()
{
    HANDLE waits[] = { m_stop.Get(), m_newFrame };
    while (WaitForSingleObject(m_stop.Get(), 0) == WAIT_TIMEOUT)
    {
        IDARG_OUT_RELEASEANDACQUIREBUFFER buffer = {};
        HRESULT hr = IddCxSwapChainReleaseAndAcquireBuffer(m_swapChain, &buffer);
        if (hr == E_PENDING)
        {
            DWORD woke = WaitForMultipleObjects(ARRAYSIZE(waits), waits, FALSE, 16);
            if (woke == WAIT_OBJECT_0 + 1 || woke == WAIT_TIMEOUT)
            {
                continue;
            }
            return;
        }
        if (FAILED(hr))
        {
            return;
        }
        // Por agora a imagem só se larga: o agente capta o monitor pela duplicação do
        // ambiente de trabalho. A entrega direta ao codificador entra aqui.
        ComPtr<IDXGIResource> surface;
        surface.Attach(buffer.MetaData.pSurface);
        surface.Reset();
        if (FAILED(IddCxSwapChainFinishedProcessingFrame(m_swapChain)))
        {
            return;
        }
    }
}
