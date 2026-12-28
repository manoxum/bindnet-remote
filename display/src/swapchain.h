// Consome as imagens que o Windows desenha num monitor virtual.
#pragma once
#include "common.h"

class SwapChainProcessor
{
public:
    SwapChainProcessor(IDDCX_SWAPCHAIN swapChain, LUID renderAdapter, HANDLE newFrame);
    ~SwapChainProcessor();

private:
    static DWORD CALLBACK ThreadMain(LPVOID self);
    void Run();
    HRESULT AttachDevice();
    void Loop();

    IDDCX_SWAPCHAIN m_swapChain;
    LUID m_renderAdapter;
    HANDLE m_newFrame;
    Microsoft::WRL::Wrappers::Event m_stop;
    HANDLE m_thread = nullptr;
    Microsoft::WRL::ComPtr<ID3D11Device> m_device;
};
