/*
 * fd_regproxy_probe.c: 极简只读硬件探针（通过 SetupAPI 打开 fd-regproxy 接口并查询 CAPS + 读取 0xB000/0xB010）。
 * 绝不执行任何写寄存器操作。
 */
#include <windows.h>
#include <setupapi.h>
#include <stdio.h>
#include <initguid.h>
#include "fd_regproxy_ioctl.h"

/* {4F6D9E20-8B5A-4B43-9F7A-52E3C9A18922} */
DEFINE_GUID(
    GUID_DEVINTERFACE_FD_REGPROXY,
    0x4f6d9e20, 0x8b5a, 0x4b43, 0x9f, 0x7a, 0x52, 0xe3, 0xc9, 0xa1, 0x89, 0x22
);

int main(void) {
    HDEVINFO devs = SetupDiGetClassDevsA(
        &GUID_DEVINTERFACE_FD_REGPROXY, NULL, NULL, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
    if (devs == INVALID_HANDLE_VALUE) {
        printf("SetupDiGetClassDevs failed: %lu\n", GetLastError());
        return 1;
    }

    SP_DEVICE_INTERFACE_DATA ifData;
    ifData.cbSize = sizeof(ifData);
    if (!SetupDiEnumDeviceInterfaces(devs, NULL, &GUID_DEVINTERFACE_FD_REGPROXY, 0, &ifData)) {
        printf("No attached fd-regproxy interface found (error=%lu)\n", GetLastError());
        SetupDiDestroyDeviceInfoList(devs);
        return 2;
    }

    DWORD needed = 0;
    SetupDiGetDeviceInterfaceDetailA(devs, &ifData, NULL, 0, &needed, NULL);
    PSP_DEVICE_INTERFACE_DETAIL_DATA_A detail = (PSP_DEVICE_INTERFACE_DETAIL_DATA_A)malloc(needed);
    if (!detail) {
        SetupDiDestroyDeviceInfoList(devs);
        return 3;
    }
    detail->cbSize = sizeof(*detail);
    if (!SetupDiGetDeviceInterfaceDetailA(devs, &ifData, detail, needed, NULL, NULL)) {
        printf("SetupDiGetDeviceInterfaceDetail failed: %lu\n", GetLastError());
        free(detail);
        SetupDiDestroyDeviceInfoList(devs);
        return 4;
    }

    printf("Found fd-regproxy interface: %s\n", detail->DevicePath);
    HANDLE h = CreateFileA(
        detail->DevicePath, GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, OPEN_EXISTING, 0, NULL);
    free(detail);
    SetupDiDestroyDeviceInfoList(devs);

    if (h == INVALID_HANDLE_VALUE) {
        printf("CreateFile failed: %lu\n", GetLastError());
        return 5;
    }

    fd_device_caps_t caps = {0};
    DWORD ret = 0;
    if (DeviceIoControl(h, IOCTL_FD_GET_CAPS, NULL, 0, &caps, sizeof(caps), &ret, NULL)) {
        printf("CAPS: VID=%04X DID=%04X BAR0_LEN=0x%X MAX_DMA=%u POLICY_V=%u\n",
               caps.vendor_id, caps.device_id, caps.bar0_len, caps.max_dma_bytes, caps.policy_version);
    } else {
        printf("IOCTL_FD_GET_CAPS failed: %lu\n", GetLastError());
    }

    const struct { uint32_t offset; const char *name; } regs[] = {
        { 0x0000u, "R_BE_SYS_ISO_CTRL" },
        { 0x0008u, "R_BE_SYS_CLK_CTRL" },
        { 0x001Cu, "R_BE_RSV_CTRL" },
        { 0x0088u, "R_BE_PLATFORM_ENABLE" },
        { 0x01E0u, "R_BE_WCPU_FW_CTRL" },
        { 0xB000u, "R_BE_HAXI_INIT_CFG1" },
        { 0xB010u, "R_BE_HAXI_DMA_STOP1" },
    };
    for (size_t i = 0; i < sizeof(regs) / sizeof(regs[0]); ++i) {
        fd_reg_access_req_t req = {0};
        req.bar_index = 0;
        req.offset = regs[i].offset;
        req.width = 4;
        uint32_t val = 0;
        if (DeviceIoControl(h, IOCTL_FD_REG_READ32, &req, sizeof(req), &val, sizeof(val), &ret, NULL)) {
            const char *tag = (val == 0xEAEAEAEAu) ? "POWER_GATED" :
                              (val == 0xDEADBEEFu) ? "DEAD_BEEF" :
                              (val == 0xFFFFFFFFu) ? "DISCONNECTED" : "ALIVE";
            printf("READ32 BAR0+0x%04X (%-20s) = 0x%08X [%s]\n",
                   regs[i].offset, regs[i].name, val, tag);
        } else {
            printf("READ32 BAR0+0x%04X (%-20s) failed: %lu\n",
                   regs[i].offset, regs[i].name, GetLastError());
        }
    }

    CloseHandle(h);
    return 0;
}
