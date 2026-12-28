// Contrato entre o controlador e o agente (o lado Rust repete estes valores).
// Mudar um campo ou um código obriga a subir BN_DISPLAY_PROTOCOL.
#pragma once

// Incluir depois de <windows.h> e <initguid.h>.
#include <winioctl.h>

// {6B1D2C3E-7A54-4E0B-9D2F-5C8A1E4B7F90}
DEFINE_GUID(GUID_DEVINTERFACE_BINDNET_DISPLAY, 0x6b1d2c3e, 0x7a54, 0x4e0b, 0x9d, 0x2f, 0x5c, 0x8a, 0x1e, 0x4b, 0x7f, 0x90);

constexpr UINT32 BN_DISPLAY_PROTOCOL = 1;
constexpr UINT32 BN_DISPLAY_MAX_MONITORS = 4;

#define IOCTL_BN_GET_INFO CTL_CODE(FILE_DEVICE_UNKNOWN, 0x800, METHOD_BUFFERED, FILE_READ_ACCESS)
#define IOCTL_BN_ADD_MONITOR CTL_CODE(FILE_DEVICE_UNKNOWN, 0x801, METHOD_BUFFERED, FILE_READ_ACCESS | FILE_WRITE_ACCESS)
#define IOCTL_BN_REMOVE_MONITOR CTL_CODE(FILE_DEVICE_UNKNOWN, 0x802, METHOD_BUFFERED, FILE_WRITE_ACCESS)

struct BnInfo
{
    UINT32 protocol;
    UINT32 maxMonitors;
};

struct BnAddRequest
{
    UINT32 width;
    UINT32 height;
    UINT32 refresh;
    // Estável por nó: o Windows lembra-se do sítio do monitor.
    GUID key;
};

struct BnAddReply
{
    UINT32 monitor;
    // Com estes dois o agente encontra o ecrã em QueryDisplayConfig.
    LUID adapter;
    UINT32 target;
};

struct BnRemoveRequest
{
    UINT32 monitor;
};
