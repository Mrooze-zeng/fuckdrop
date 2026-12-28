#ifndef FD_REGPROXY_POLICY_H
#define FD_REGPROXY_POLICY_H

#include <stdint.h>
#include <stdbool.h>

typedef struct fd_reg_range {
    uint8_t  bar_index;
    uint32_t start_offset;
    uint32_t end_offset;
    bool     allow_write;
} fd_reg_range_t;

typedef struct fd_device_policy {
    uint16_t vendor_id;
    uint16_t device_id;
    uint32_t max_dma_bytes;
    const fd_reg_range_t *ranges;
    uint32_t range_count;
} fd_device_policy_t;

/* Realtek RTL8922AE (10EC:8922) 受控窗口（已对齐 Linux rtw89/reg.h）：
 *   0x0000..0x0200 系统上电控制区：
 *     R_BE_SYS_ISO_CTRL    = 0x0000
 *     R_BE_SYS_CLK_CTRL    = 0x0008
 *     R_BE_RSV_CTRL        = 0x001C
 *     R_BE_PLATFORM_ENABLE = 0x0088
 *     R_BE_PMC_DBG_CTRL2   = 0x00CC
 *     R_BE_SYS_CFG5        = 0x0170
 *     R_BE_WCPU_FW_CTRL    = 0x01E0
 *   0xB000..0xB100 HAXI/DMA 控制区：
 *     R_BE_HAXI_INIT_CFG1              = 0xB000
 *     R_BE_HAXI_DMA_STOP1              = 0xB010
 *     R_BE_HAXI_MST_WDT_TIMEOUT_SEL_V1 = 0xB02C
 *     R_BE_HAXI_IDCT_MSK               = 0xB0B8
 *     R_BE_HAXI_IDCT                   = 0xB0BC */
static const fd_reg_range_t k_rtl8922ae_ranges[] = {
    { 0, 0x0000u, 0x0200u, true  },
    { 0, 0xB000u, 0xB100u, true  },
    { 0, 0x0200u, 0x0400u, false },
    { 0, 0x0244u, 0x0248u, true  }, /* R_BE_AFE_ON_CTRL1 */
};

static const fd_device_policy_t k_supported_policies[] = {
    {
        0x10ECu,
        0x8922u,
        16u * 1024u * 1024u,
        k_rtl8922ae_ranges,
        (uint32_t)(sizeof(k_rtl8922ae_ranges) / sizeof(k_rtl8922ae_ranges[0]))
    }
};

static inline bool fd_policy_check_reg(
    uint16_t vendor_id,
    uint16_t device_id,
    uint8_t bar_index,
    uint32_t offset,
    uint32_t width,
    bool is_write
) {
    if (!(width == 1u || width == 2u || width == 4u)) {
        return false;
    }
    if ((offset % width) != 0u) {
        return false;
    }
    if (offset > UINT32_MAX - width) {
        return false;
    }

    uint32_t end = offset + width;
    uint32_t policy_count =
        (uint32_t)(sizeof(k_supported_policies) / sizeof(k_supported_policies[0]));

    for (uint32_t i = 0; i < policy_count; ++i) {
        const fd_device_policy_t *p = &k_supported_policies[i];
        if (p->vendor_id == vendor_id && p->device_id == device_id) {
            for (uint32_t j = 0; j < p->range_count; ++j) {
                const fd_reg_range_t *r = &p->ranges[j];
                if (r->bar_index == bar_index &&
                    offset >= r->start_offset &&
                    end <= r->end_offset &&
                    (!is_write || r->allow_write)) {
                    return true;
                }
            }
            return false;
        }
    }
    return false;
}

static inline bool fd_policy_check_dma(
    uint16_t vendor_id,
    uint16_t device_id,
    uint32_t requested_bytes
) {
    if (requested_bytes == 0u) {
        return false;
    }
    uint32_t policy_count =
        (uint32_t)(sizeof(k_supported_policies) / sizeof(k_supported_policies[0]));
    for (uint32_t i = 0; i < policy_count; ++i) {
        const fd_device_policy_t *p = &k_supported_policies[i];
        if (p->vendor_id == vendor_id && p->device_id == device_id) {
            return requested_bytes <= p->max_dma_bytes;
        }
    }
    return false;
}

#endif /* FD_REGPROXY_POLICY_H */
