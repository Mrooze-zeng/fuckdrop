/*
 * fd-regproxy: 受白名单约束的 Windows UMDF 2.x 寄存器代理驱动。
 *
 * 与通用任意 BAR 读写代理的关键区别：
 *   所有 READ/WRITE/DMA 请求在驱动入口即通过 fd_regproxy_policy.h 校验
 *   （芯片 VID/DID、BAR 编号、偏移区间、对齐、只读属性、DMA 预算上限）。
 *
 * 安全说明：默认仅做离线编译验证，未对齐 rtw89_8922ae 真实寄存器表前不得安装到主网卡。
 */

#include "fd_regproxy_ioctl.h"
#include "fd_regproxy_policy.h"

#ifdef FD_REGPROXY_HAVE_WDK
#define WIN32_NO_STATUS
#include <windows.h>
#undef WIN32_NO_STATUS
#include <ntstatus.h>
#include <wdf.h>
#include <initguid.h>

/* {4F6D9E20-8B5A-4B43-9F7A-52E3C9A18922} */
DEFINE_GUID(
    GUID_DEVINTERFACE_FD_REGPROXY,
    0x4f6d9e20, 0x8b5a, 0x4b43, 0x9f, 0x7a, 0x52, 0xe3, 0xc9, 0xa1, 0x89, 0x22
);

typedef struct _FD_DEVICE_CONTEXT {
    uint16_t vendor_id;
    uint16_t device_id;
    PVOID    bar0_va;
    SIZE_T   bar0_len;
    PVOID    dma_ring_va;
    SIZE_T   dma_ring_len;
} FD_DEVICE_CONTEXT, *PFD_DEVICE_CONTEXT;

WDF_DECLARE_CONTEXT_TYPE_WITH_NAME(FD_DEVICE_CONTEXT, FdGetDeviceContext)

DRIVER_INITIALIZE DriverEntry;
EVT_WDF_DRIVER_DEVICE_ADD FdEvtDeviceAdd;
EVT_WDF_DEVICE_PREPARE_HARDWARE FdEvtPrepareHardware;
EVT_WDF_DEVICE_RELEASE_HARDWARE FdEvtReleaseHardware;
EVT_WDF_IO_QUEUE_IO_DEVICE_CONTROL FdEvtIoDeviceControl;

NTSTATUS
DriverEntry(
    _In_ PDRIVER_OBJECT DriverObject,
    _In_ PUNICODE_STRING RegistryPath
)
{
    WDF_DRIVER_CONFIG config;
    WDF_DRIVER_CONFIG_INIT(&config, FdEvtDeviceAdd);
    return WdfDriverCreate(DriverObject, RegistryPath, WDF_NO_OBJECT_ATTRIBUTES, &config, WDF_NO_HANDLE);
}

NTSTATUS
FdEvtDeviceAdd(
    _In_ WDFDRIVER Driver,
    _Inout_ PWDFDEVICE_INIT DeviceInit
)
{
    UNREFERENCED_PARAMETER(Driver);

    WDF_PNPPOWER_EVENT_CALLBACKS pnpCallbacks;
    WDF_PNPPOWER_EVENT_CALLBACKS_INIT(&pnpCallbacks);
    pnpCallbacks.EvtDevicePrepareHardware = FdEvtPrepareHardware;
    pnpCallbacks.EvtDeviceReleaseHardware = FdEvtReleaseHardware;
    WdfDeviceInitSetPnpPowerEventCallbacks(DeviceInit, &pnpCallbacks);

    WDF_OBJECT_ATTRIBUTES devAttrs;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&devAttrs, FD_DEVICE_CONTEXT);

    WDFDEVICE device;
    NTSTATUS status = WdfDeviceCreate(&DeviceInit, &devAttrs, &device);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    PFD_DEVICE_CONTEXT ctx = FdGetDeviceContext(device);
    /* 默认策略绑定 Realtek RTL8922AE (10EC:8922) */
    ctx->vendor_id = 0x10ECu;
    ctx->device_id = 0x8922u;
    ctx->bar0_va = NULL;
    ctx->bar0_len = 0;
    ctx->dma_ring_va = NULL;
    ctx->dma_ring_len = 0;

    status = WdfDeviceCreateDeviceInterface(device, &GUID_DEVINTERFACE_FD_REGPROXY, NULL);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    WDF_IO_QUEUE_CONFIG queueConfig;
    WDF_IO_QUEUE_CONFIG_INIT_DEFAULT_QUEUE(&queueConfig, WdfIoQueueDispatchSequential);
    queueConfig.EvtIoDeviceControl = FdEvtIoDeviceControl;

    return WdfIoQueueCreate(device, &queueConfig, WDF_NO_OBJECT_ATTRIBUTES, WDF_NO_HANDLE);
}

NTSTATUS
FdEvtPrepareHardware(
    _In_ WDFDEVICE Device,
    _In_ WDFCMRESLIST ResourcesRaw,
    _In_ WDFCMRESLIST ResourcesTranslated
)
{
    UNREFERENCED_PARAMETER(ResourcesRaw);
    PFD_DEVICE_CONTEXT ctx = FdGetDeviceContext(Device);
    ULONG count = WdfCmResourceListGetCount(ResourcesTranslated);

    for (ULONG i = 0; i < count; ++i) {
        PCM_PARTIAL_RESOURCE_DESCRIPTOR desc = WdfCmResourceListGetDescriptor(ResourcesTranslated, i);
        if (desc->Type == CmResourceTypeMemory && ctx->bar0_va == NULL) {
            PVOID mapped = NULL;
            NTSTATUS status = WdfDeviceMapIoSpace(
                Device,
                desc->u.Memory.Start,
                desc->u.Memory.Length,
                MmNonCached,
                &mapped
            );
            if (!NT_SUCCESS(status)) {
                return status;
            }
            ctx->bar0_va = mapped;
            ctx->bar0_len = desc->u.Memory.Length;
            break;
        }
    }
    return STATUS_SUCCESS;
}

NTSTATUS
FdEvtReleaseHardware(
    _In_ WDFDEVICE Device,
    _In_ WDFCMRESLIST ResourcesTranslated
)
{
    UNREFERENCED_PARAMETER(ResourcesTranslated);
    PFD_DEVICE_CONTEXT ctx = FdGetDeviceContext(Device);
    if (ctx->dma_ring_va != NULL) {
        VirtualFree(ctx->dma_ring_va, 0, MEM_RELEASE);
        ctx->dma_ring_va = NULL;
        ctx->dma_ring_len = 0;
    }
    if (ctx->bar0_va != NULL) {
        WdfDeviceUnmapIoSpace(Device, ctx->bar0_va, ctx->bar0_len);
        ctx->bar0_va = NULL;
        ctx->bar0_len = 0;
    }
    return STATUS_SUCCESS;
}

VOID
FdEvtIoDeviceControl(
    _In_ WDFQUEUE Queue,
    _In_ WDFREQUEST Request,
    _In_ size_t OutputBufferLength,
    _In_ size_t InputBufferLength,
    _In_ ULONG IoControlCode
)
{
    UNREFERENCED_PARAMETER(OutputBufferLength);
    UNREFERENCED_PARAMETER(InputBufferLength);

    WDFDEVICE device = WdfIoQueueGetDevice(Queue);
    PFD_DEVICE_CONTEXT ctx = FdGetDeviceContext(device);
    NTSTATUS status = STATUS_INVALID_DEVICE_REQUEST;
    ULONG_PTR info = 0;

    if (IoControlCode == IOCTL_FD_REG_READ32 || IoControlCode == IOCTL_FD_REG_WRITE32) {
        fd_reg_access_req_t *req = NULL;
        size_t len = 0;
        status = WdfRequestRetrieveInputBuffer(Request, sizeof(*req), (PVOID *)&req, &len);
        if (!NT_SUCCESS(status)) {
            WdfRequestComplete(Request, status);
            return;
        }

        bool is_write = (IoControlCode == IOCTL_FD_REG_WRITE32);
        if (!fd_policy_check_reg(
                ctx->vendor_id, ctx->device_id, req->bar_index, req->offset, req->width, is_write)) {
            WdfRequestComplete(Request, STATUS_ACCESS_DENIED);
            return;
        }

        if (ctx->bar0_va == NULL || (SIZE_T)req->offset + req->width > ctx->bar0_len) {
            WdfRequestComplete(Request, STATUS_INVALID_ADDRESS);
            return;
        }

        PUCHAR base = (PUCHAR)ctx->bar0_va + req->offset;
        if (is_write) {
            WDF_WRITE_REGISTER_ULONG(device, (PULONG)base, req->value);
            status = STATUS_SUCCESS;
        } else {
            uint32_t *outVal = NULL;
            status = WdfRequestRetrieveOutputBuffer(Request, sizeof(*outVal), (PVOID *)&outVal, &len);
            if (NT_SUCCESS(status)) {
                *outVal = WDF_READ_REGISTER_ULONG(device, (PULONG)base);
                info = sizeof(*outVal);
            }
        }
    } else if (IoControlCode == IOCTL_FD_DMA_ALLOC) {
        fd_dma_alloc_req_t *req = NULL;
        size_t len = 0;
        status = WdfRequestRetrieveInputBuffer(Request, sizeof(*req), (PVOID *)&req, &len);
        if (!NT_SUCCESS(status)) {
            WdfRequestComplete(Request, status);
            return;
        }
        if (!fd_policy_check_dma(ctx->vendor_id, ctx->device_id, req->requested_bytes)) {
            WdfRequestComplete(Request, STATUS_ACCESS_DENIED);
            return;
        }
        fd_dma_alloc_resp_t *resp = NULL;
        status = WdfRequestRetrieveOutputBuffer(Request, sizeof(*resp), (PVOID *)&resp, &len);
        if (!NT_SUCCESS(status)) {
            WdfRequestComplete(Request, status);
            return;
        }
        if (ctx->dma_ring_va != NULL) {
            VirtualFree(ctx->dma_ring_va, 0, MEM_RELEASE);
            ctx->dma_ring_va = NULL;
            ctx->dma_ring_len = 0;
        }
        PVOID mem = VirtualAlloc(NULL, req->requested_bytes, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        if (mem == NULL) {
            status = STATUS_INSUFFICIENT_RESOURCES;
        } else {
            ctx->dma_ring_va = mem;
            ctx->dma_ring_len = req->requested_bytes;
            resp->user_va = (uint64_t)(ULONG_PTR)mem;
            resp->allocated_bytes = req->requested_bytes;
            resp->reserved = 0;
            info = sizeof(*resp);
            status = STATUS_SUCCESS;
        }
    } else if (IoControlCode == IOCTL_FD_GET_CAPS) {
        fd_device_caps_t *caps = NULL;
        size_t len = 0;
        status = WdfRequestRetrieveOutputBuffer(Request, sizeof(*caps), (PVOID *)&caps, &len);
        if (NT_SUCCESS(status)) {
            caps->vendor_id = ctx->vendor_id;
            caps->device_id = ctx->device_id;
            caps->bar0_len = (uint32_t)ctx->bar0_len;
            caps->max_dma_bytes = 16u * 1024u * 1024u;
            caps->policy_version = 1u;
            info = sizeof(*caps);
        }
    }

    WdfRequestCompleteWithInformation(Request, status, info);
}
#else
/* 无 WDK 时的策略门控自检函数，供宿主单元测试与静态审计复用。 */
bool fd_regproxy_gate_ioctl(
    uint16_t vendor_id,
    uint16_t device_id,
    uint32_t ioctl_code,
    const fd_reg_access_req_t *req
) {
    if (!req) {
        return false;
    }
    if (ioctl_code == IOCTL_FD_REG_READ32) {
        return fd_policy_check_reg(vendor_id, device_id, req->bar_index, req->offset, req->width, false);
    }
    if (ioctl_code == IOCTL_FD_REG_WRITE32) {
        return fd_policy_check_reg(vendor_id, device_id, req->bar_index, req->offset, req->width, true);
    }
    return false;
}
#endif
