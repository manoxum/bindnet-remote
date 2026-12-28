// Pedidos do agente. O IddCx desvia os IOCTL para esta chamada.
#include "monitor.h"

template <typename T> static NTSTATUS Input(WDFREQUEST request, T*& value)
{
    return WdfRequestRetrieveInputBuffer(request, sizeof(T), reinterpret_cast<PVOID*>(&value), nullptr);
}

template <typename T> static NTSTATUS Output(WDFREQUEST request, T*& value)
{
    return WdfRequestRetrieveOutputBuffer(request, sizeof(T), reinterpret_cast<PVOID*>(&value), nullptr);
}

void ControlRequest(WDFDEVICE device, WDFREQUEST request, size_t, size_t, ULONG code)
{
    DeviceState* state = WdfObjectGet_DeviceContext(device)->state;
    WDFFILEOBJECT owner = WdfRequestGetFileObject(request);
    NTSTATUS status = STATUS_INVALID_DEVICE_REQUEST;
    size_t written = 0;

    if (code == IOCTL_BN_GET_INFO)
    {
        BnInfo* info = nullptr;
        status = Output(request, info);
        if (NT_SUCCESS(status))
        {
            *info = { BN_DISPLAY_PROTOCOL, BN_DISPLAY_MAX_MONITORS };
            written = sizeof(*info);
        }
    }
    else if (code == IOCTL_BN_ADD_MONITOR)
    {
        BnAddRequest* input = nullptr;
        BnAddReply* output = nullptr;
        status = Input(request, input);
        if (NT_SUCCESS(status))
        {
            status = Output(request, output);
        }
        if (NT_SUCCESS(status))
        {
            // Com METHOD_BUFFERED a entrada e a saída partilham memória: copia-se antes.
            const BnAddRequest asked = *input;
            BnAddReply reply = {};
            status = AddMonitor(*state, owner, asked, reply);
            if (NT_SUCCESS(status))
            {
                *output = reply;
                written = sizeof(reply);
            }
        }
    }
    else if (code == IOCTL_BN_REMOVE_MONITOR)
    {
        BnRemoveRequest* input = nullptr;
        status = Input(request, input);
        if (NT_SUCCESS(status))
        {
            status = RemoveMonitor(*state, owner, input->monitor);
        }
    }
    WdfRequestCompleteWithInformation(request, status, written);
}
