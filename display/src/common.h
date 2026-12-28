// Cabeçalhos comuns. Derivado do IddSampleDriver da Microsoft (MS-PL, ver LICENSE.ms-pl).
#pragma once

#define NOMINMAX
#include <windows.h>
#include <bugcodes.h>
#include <wudfwdm.h>
#include <wdf.h>
#include <iddcx.h>

#include <avrt.h>
#include <d3d11_2.h>
#include <dxgi1_5.h>
#include <initguid.h>
#include <wrl.h>

#include <array>
#include <memory>
#include <mutex>

#include "protocol.h"
