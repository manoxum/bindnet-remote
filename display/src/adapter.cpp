// O adaptador gráfico virtual. Derivado do IddSampleDriver da Microsoft (MS-PL).
#include "monitor.h"

void InitAdapter(WDFDEVICE device)
{
    DeviceState* state = WdfObjectGet_DeviceContext(device)->state;
    if (state->adapter)
    {
        return;
    }
    IDDCX_ENDPOINT_VERSION version = {};
    version.Size = sizeof(version);
    version.MajorVer = 1;

    IDDCX_ADAPTER_CAPS caps = {};
    caps.Size = sizeof(caps);
    caps.MaxMonitorsSupported = BN_DISPLAY_MAX_MONITORS;
    caps.EndPointDiagnostics.Size = sizeof(caps.EndPointDiagnostics);
    caps.EndPointDiagnostics.GammaSupport = IDDCX_FEATURE_IMPLEMENTATION_NONE;
    caps.EndPointDiagnostics.TransmissionType = IDDCX_TRANSMISSION_TYPE_WIRED_OTHER;
    caps.EndPointDiagnostics.pEndPointFriendlyName = L"Bindnet Display";
    caps.EndPointDiagnostics.pEndPointManufacturerName = L"Bindnet";
    caps.EndPointDiagnostics.pEndPointModelName = L"Bindnet Virtual Monitor";
    caps.EndPointDiagnostics.pFirmwareVersion = &version;
    caps.EndPointDiagnostics.pHardwareVersion = &version;

    WDF_OBJECT_ATTRIBUTES attributes;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attributes, DeviceContext);

    IDARG_IN_ADAPTER_INIT init = {};
    init.WdfDevice = device;
    init.pCaps = &caps;
    init.ObjectAttributes = &attributes;
    IDARG_OUT_ADAPTER_INIT result = {};
    if (NT_SUCCESS(IddCxAdapterInitAsync(&init, &result)))
    {
        state->adapter = result.AdapterObject;
        WdfObjectGet_DeviceContext(result.AdapterObject)->state = state;
    }
}

NTSTATUS AdapterInitFinished(IDDCX_ADAPTER adapter, const IDARG_IN_ADAPTER_INIT_FINISHED* args)
{
    DeviceState* state = WdfObjectGet_DeviceContext(adapter)->state;
    std::lock_guard<std::mutex> guard(state->lock);
    // Os monitores só chegam a pedido; aqui nenhum é ligado.
    state->ready = NT_SUCCESS(args->AdapterInitStatus);
    return STATUS_SUCCESS;
}

NTSTATUS AdapterCommitModes(IDDCX_ADAPTER, const IDARG_IN_COMMITMODES*)
{
    return STATUS_SUCCESS;
}
