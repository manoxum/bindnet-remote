// Um monitor virtual e o dispositivo que os guarda.
#pragma once
#include "common.h"
#include "swapchain.h"

struct MonitorState
{
    UINT32 width = 0;
    UINT32 height = 0;
    UINT32 refresh = 0;
    std::unique_ptr<SwapChainProcessor> processor;
};

struct DeviceState
{
    IDDCX_ADAPTER adapter = nullptr;
    bool ready = false;
    std::mutex lock;
    // O índice é o número do conector; o dono é quem abriu o controlador.
    std::array<IDDCX_MONITOR, BN_DISPLAY_MAX_MONITORS> monitors = {};
    std::array<WDFFILEOBJECT, BN_DISPLAY_MAX_MONITORS> owners = {};
};

struct DeviceContext
{
    DeviceState* state;
};
WDF_DECLARE_CONTEXT_TYPE(DeviceContext);

struct MonitorContext
{
    MonitorState* state;
};
WDF_DECLARE_CONTEXT_TYPE(MonitorContext);

void InitAdapter(WDFDEVICE device);
NTSTATUS AddMonitor(DeviceState& device, WDFFILEOBJECT owner, const BnAddRequest& request, BnAddReply& reply);
NTSTATUS RemoveMonitor(DeviceState& device, WDFFILEOBJECT owner, UINT32 monitor);
void RemoveOwnedMonitors(DeviceState& device, WDFFILEOBJECT owner);

EVT_IDD_CX_DEVICE_IO_CONTROL ControlRequest;
EVT_IDD_CX_ADAPTER_INIT_FINISHED AdapterInitFinished;
EVT_IDD_CX_ADAPTER_COMMIT_MODES AdapterCommitModes;
EVT_IDD_CX_PARSE_MONITOR_DESCRIPTION ParseMonitorDescription;
EVT_IDD_CX_MONITOR_GET_DEFAULT_DESCRIPTION_MODES DefaultModes;
EVT_IDD_CX_MONITOR_QUERY_TARGET_MODES TargetModes;
EVT_IDD_CX_MONITOR_ASSIGN_SWAPCHAIN AssignSwapChain;
EVT_IDD_CX_MONITOR_UNASSIGN_SWAPCHAIN UnassignSwapChain;
