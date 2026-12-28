// Ligar e desligar monitores a pedido.
#include "monitor.h"

static void MonitorCleanup(WDFOBJECT monitor)
{
    delete WdfObjectGet_MonitorContext(monitor)->state;
}

static NTSTATUS Arrive(DeviceState& device, UINT32 slot, const BnAddRequest& request, BnAddReply& reply)
{
    IDDCX_MONITOR_INFO info = {};
    info.Size = sizeof(info);
    info.MonitorType = DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI;
    info.ConnectorIndex = slot;
    info.MonitorContainerId = request.key;
    // Sem EDID: os modos são os que o agente pediu.
    info.MonitorDescription.Size = sizeof(info.MonitorDescription);
    info.MonitorDescription.Type = IDDCX_MONITOR_DESCRIPTION_TYPE_EDID;

    WDF_OBJECT_ATTRIBUTES attributes;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attributes, MonitorContext);
    attributes.EvtCleanupCallback = MonitorCleanup;
    IDARG_IN_MONITORCREATE create = {};
    create.ObjectAttributes = &attributes;
    create.pMonitorInfo = &info;
    IDARG_OUT_MONITORCREATE created = {};
    NTSTATUS status = IddCxMonitorCreate(device.adapter, &create, &created);
    if (!NT_SUCCESS(status))
    {
        return status;
    }
    MonitorState* state = new MonitorState();
    state->width = request.width;
    state->height = request.height;
    state->refresh = request.refresh;
    WdfObjectGet_MonitorContext(created.MonitorObject)->state = state;

    IDARG_OUT_MONITORARRIVAL arrival = {};
    status = IddCxMonitorArrival(created.MonitorObject, &arrival);
    if (!NT_SUCCESS(status))
    {
        WdfObjectDelete(reinterpret_cast<WDFOBJECT>(created.MonitorObject));
        return status;
    }
    device.monitors[slot] = created.MonitorObject;
    reply.monitor = slot;
    reply.adapter = arrival.OsAdapterLuid;
    reply.target = arrival.OsTargetId;
    return STATUS_SUCCESS;
}

NTSTATUS AddMonitor(DeviceState& device, WDFFILEOBJECT owner, const BnAddRequest& request, BnAddReply& reply)
{
    // O que vem de fora valida-se antes de criar seja o que for.
    if (request.width < 640 || request.width > 3840 || request.height < 480 || request.height > 3840 || request.refresh < 24 || request.refresh > 144)
    {
        return STATUS_INVALID_PARAMETER;
    }
    std::lock_guard<std::mutex> guard(device.lock);
    if (!device.ready)
    {
        return STATUS_DEVICE_NOT_READY;
    }
    for (UINT32 slot = 0; slot < BN_DISPLAY_MAX_MONITORS; slot++)
    {
        if (!device.monitors[slot])
        {
            NTSTATUS status = Arrive(device, slot, request, reply);
            if (NT_SUCCESS(status))
            {
                device.owners[slot] = owner;
            }
            return status;
        }
    }
    return STATUS_INSUFFICIENT_RESOURCES;
}

NTSTATUS RemoveMonitor(DeviceState& device, WDFFILEOBJECT owner, UINT32 monitor)
{
    std::lock_guard<std::mutex> guard(device.lock);
    // Cada um só retira os seus.
    if (monitor >= BN_DISPLAY_MAX_MONITORS || !device.monitors[monitor] || device.owners[monitor] != owner)
    {
        return STATUS_NOT_FOUND;
    }
    NTSTATUS status = IddCxMonitorDeparture(device.monitors[monitor]);
    if (NT_SUCCESS(status))
    {
        device.monitors[monitor] = nullptr;
        device.owners[monitor] = nullptr;
    }
    return status;
}

void RemoveOwnedMonitors(DeviceState& device, WDFFILEOBJECT owner)
{
    for (UINT32 slot = 0; slot < BN_DISPLAY_MAX_MONITORS; slot++)
    {
        RemoveMonitor(device, owner, slot);
    }
}
