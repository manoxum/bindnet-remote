// Modos de vídeo e swapchain de cada monitor. Derivado do IddSampleDriver (MS-PL).
#include "monitor.h"

static void FillSignal(DISPLAYCONFIG_VIDEO_SIGNAL_INFO& signal, const MonitorState& monitor, UINT32 divider)
{
    signal.totalSize.cx = signal.activeSize.cx = monitor.width;
    signal.totalSize.cy = signal.activeSize.cy = monitor.height;
    signal.AdditionalSignalInfo.vSyncFreqDivider = divider;
    signal.AdditionalSignalInfo.videoStandard = 255;
    signal.vSyncFreq.Numerator = monitor.refresh;
    signal.vSyncFreq.Denominator = 1;
    signal.hSyncFreq.Numerator = monitor.refresh * monitor.height;
    signal.hSyncFreq.Denominator = 1;
    signal.scanLineOrdering = DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE;
    signal.pixelRate = static_cast<UINT64>(monitor.refresh) * monitor.width * monitor.height;
}

// Nenhum monitor nosso traz EDID, por isso não há descrição para interpretar.
NTSTATUS ParseMonitorDescription(const IDARG_IN_PARSEMONITORDESCRIPTION*, IDARG_OUT_PARSEMONITORDESCRIPTION*)
{
    return STATUS_INVALID_PARAMETER;
}

NTSTATUS DefaultModes(IDDCX_MONITOR object, const IDARG_IN_GETDEFAULTDESCRIPTIONMODES* in, IDARG_OUT_GETDEFAULTDESCRIPTIONMODES* out)
{
    out->DefaultMonitorModeBufferOutputCount = 1;
    out->PreferredMonitorModeIdx = 0;
    if (in->DefaultMonitorModeBufferInputCount == 0)
    {
        return STATUS_SUCCESS;
    }
    IDDCX_MONITOR_MODE mode = {};
    mode.Size = sizeof(mode);
    mode.Origin = IDDCX_MONITOR_MODE_ORIGIN_DRIVER;
    FillSignal(mode.MonitorVideoSignalInfo, *WdfObjectGet_MonitorContext(object)->state, 0);
    in->pDefaultMonitorModes[0] = mode;
    return STATUS_SUCCESS;
}

NTSTATUS TargetModes(IDDCX_MONITOR object, const IDARG_IN_QUERYTARGETMODES* in, IDARG_OUT_QUERYTARGETMODES* out)
{
    out->TargetModeBufferOutputCount = 1;
    if (in->TargetModeBufferInputCount >= 1)
    {
        IDDCX_TARGET_MODE mode = {};
        mode.Size = sizeof(mode);
        FillSignal(mode.TargetVideoSignalInfo.targetVideoSignalInfo, *WdfObjectGet_MonitorContext(object)->state, 1);
        in->pTargetModes[0] = mode;
    }
    return STATUS_SUCCESS;
}

NTSTATUS AssignSwapChain(IDDCX_MONITOR object, const IDARG_IN_SETSWAPCHAIN* args)
{
    MonitorState* state = WdfObjectGet_MonitorContext(object)->state;
    state->processor.reset();
    state->processor = std::make_unique<SwapChainProcessor>(args->hSwapChain, args->RenderAdapterLuid, args->hNextSurfaceAvailable);
    return STATUS_SUCCESS;
}

NTSTATUS UnassignSwapChain(IDDCX_MONITOR object)
{
    WdfObjectGet_MonitorContext(object)->state->processor.reset();
    return STATUS_SUCCESS;
}
