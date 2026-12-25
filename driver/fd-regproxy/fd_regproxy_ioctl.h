#ifndef FD_REGPROXY_IOCTL_H
#define FD_REGPROXY_IOCTL_H

#include <stdint.h>

/* 强类型受控 IOCTL 定义：绝不暴露无约束物理内存或任意 BAR 映射。 */
#define FD_REGPROXY_DEVICE_TYPE 0x8000u

#define IOCTL_FD_REG_READ32  ((FD_REGPROXY_DEVICE_TYPE << 16) | (0x0801u << 2))
#define IOCTL_FD_REG_WRITE32 ((FD_REGPROXY_DEVICE_TYPE << 16) | (0x0802u << 2))
#define IOCTL_FD_DMA_ALLOC   ((FD_REGPROXY_DEVICE_TYPE << 16) | (0x0803u << 2))
#define IOCTL_FD_GET_CAPS    ((FD_REGPROXY_DEVICE_TYPE << 16) | (0x0804u << 2))

typedef struct fd_reg_access_req {
    uint8_t  bar_index;
    uint8_t  reserved[3];
    uint32_t offset;
    uint32_t width;
    uint32_t value;
} fd_reg_access_req_t;

typedef struct fd_dma_alloc_req {
    uint32_t requested_bytes;
    uint32_t alignment;
} fd_dma_alloc_req_t;

typedef struct fd_dma_alloc_resp {
    uint64_t user_va;
    uint32_t allocated_bytes;
    uint32_t reserved;
} fd_dma_alloc_resp_t;

typedef struct fd_device_caps {
    uint16_t vendor_id;
    uint16_t device_id;
    uint32_t bar0_len;
    uint32_t max_dma_bytes;
    uint32_t policy_version;
} fd_device_caps_t;

#endif /* FD_REGPROXY_IOCTL_H */
