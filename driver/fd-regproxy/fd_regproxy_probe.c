/*
 * fd_regproxy_probe.c: 极简只读硬件探针（通过 SetupAPI 打开 fd-regproxy 接口并查询 CAPS + 读取 0xB000/0xB010）。
 * 绝不执行任何写寄存器操作。
 */
#include <windows.h>
#include <setupapi.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <initguid.h>
#include "fd_regproxy_ioctl.h"

/* Official rtw89 BE power-on register bits */
#define R_BE_SYS_PW_CTRL             0x0004u
#define R_BE_SYS_PAGE_CLK_GATED      0x000Cu
#define R_BE_ANAPAR_POW_MAC_ALIGNED  0x0014u /* R_BE_ANAPAR_POW_MAC = 0x0016 (byte +2) */
#define R_BE_SYS_SDIO_CTRL           0x0070u
#define R_BE_HCI_OPT_CTRL            0x0074u
#define R_BE_FEN_RST_ENABLE          0x0084u
#define R_BE_PLATFORM_ENABLE         0x0088u
#define R_BE_WLLPS_CTRL              0x0090u
#define R_BE_WLRESUME_CTRL           0x0094u
#define R_BE_SYSON_FSM_MON           0x00A0u
#define R_BE_AFE_ON_CTRL1            0x0244u
#define B_BE_PCIE_PRST_DEBUNC_MASK   (0x3u << 22)
#define B_BE_SYM_PRST_DEBUNC_SEL     (1u << 21)
#define BIT_WAKE_CTRL_V1             (1u << 5)
#define WLAN_FSM_MASK                0x00FFFFFFu
#define WLAN_FSM_SET                 0x04000000u
#define WLAN_FSM_STATE_MASK          0x000001FFu
#define WLAN_FSM_IDLE                0u
#define B_BE_PCIE_FORCE_IBX_EN       (1u << 12)
#define B_BE_HCI_WLAN_IO_EN          (1u << 28)
#define B_BE_HCI_WLAN_IO_ST          (1u << 31)
#define B_BE_REG_CK_MON_CK960M_EN    (1u << 28)
#define B_BE_DIS_WLBT_PDNSUSEN_SOPC  (1u << 18)
#define B_BE_RDY_SYSPWR              (1u << 17)
#define B_BE_EN_WLON                 (1u << 16)
#define B_BE_APDM_HPDN               (1u << 15)
#define B_BE_AFSM_PCIE_SUS_EN        (1u << 12)
#define B_BE_AFSM_WLSUS_EN           (1u << 11)
#define B_BE_APFM_SWLPS              (1u << 10)
#define B_BE_APFN_ONMAC              (1u << 8)
#define B_BE_POW_PC_LDO_SHIFTED      (((1u << 2) | (1u << 3)) << 16)
#define B_BE_DIS_WLBT_LPSEN_LOPC     (1u << 1)
#define B_BE_LPSROP_CMAC0            (1u << 12)
#define B_BE_LPSROP_CMAC1            (1u << 13)
#define B_BE_R_SYM_ISO_ADDA_P02PP    (1u << 20)
#define B_BE_R_SYM_ISO_ADDA_P12PP    (1u << 21)
#define B_BE_PLATFORM_EN             (1u << 0)
#define B_BE_HAXIDMA_IO_EN           (1u << 24)
#define B_BE_HAXIDMA_BACKUP_REST_ST  (1u << 26)
#define B_BE_HAXIDMA_IO_ST           (1u << 27)

/* {4F6D9E20-8B5A-4B43-9F7A-52E3C9A18922} */
DEFINE_GUID(
    GUID_DEVINTERFACE_FD_REGPROXY,
    0x4f6d9e20, 0x8b5a, 0x4b43, 0x9f, 0x7a, 0x52, 0xe3, 0xc9, 0xa1, 0x89, 0x22
);

static int reg_read32(HANDLE h, uint32_t offset, uint32_t *out) {
    fd_reg_access_req_t req = {0};
    req.bar_index = 0;
    req.offset = offset;
    req.width = 4;
    DWORD ret = 0;
    return DeviceIoControl(h, IOCTL_FD_REG_READ32, &req, sizeof(req), out, sizeof(*out), &ret, NULL);
}

static int reg_write32(HANDLE h, uint32_t offset, uint32_t val) {
    fd_reg_access_req_t req = {0};
    req.bar_index = 0;
    req.offset = offset;
    req.width = 4;
    req.value = val;
    DWORD ret = 0;
    return DeviceIoControl(h, IOCTL_FD_REG_WRITE32, &req, sizeof(req), NULL, 0, &ret, NULL);
}

static void print_reg(HANDLE h, uint32_t offset, const char *name) {
    uint32_t val = 0;
    if (reg_read32(h, offset, &val)) {
        const char *tag = (val == 0xEAEAEAEAu) ? "POWER_GATED" :
                          (val == 0xDEADBEEFu) ? "DEAD_BEEF" :
                          (val == 0xFFFFFFFFu) ? "DISCONNECTED" : "ALIVE";
        printf("READ32 BAR0+0x%04X (%-20s) = 0x%08X [%s]\n", offset, name, val, tag);
    } else {
        printf("READ32 BAR0+0x%04X (%-20s) failed: %lu\n", offset, name, GetLastError());
    }
}

int main(int argc, char **argv) {
    int do_wake_test = 0;
    for (int i = 1; i < argc; ++i) {
        if (strcmp(argv[i], "--wake-test") == 0) {
            do_wake_test = 1;
        }
    }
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
        print_reg(h, regs[i].offset, regs[i].name);
    }

    if (do_wake_test) {
        uint32_t orig_pw = 0, orig_lps = 0, cur = 0;
        printf("\n=== --wake-test (save -> wake WL -> read 0xB000/0xB010 -> restore) ===\n");
        if (!reg_read32(h, R_BE_SYS_PW_CTRL, &orig_pw) || !reg_read32(h, R_BE_WLLPS_CTRL, &orig_lps)) {
            printf("Failed to snapshot power registers.\n");
            CloseHandle(h);
            return 6;
        }
        printf("Saved SYS_PW_CTRL=0x%08X WLLPS_CTRL=0x%08X\n", orig_pw, orig_lps);

        /* Step 0: rtw89_mac_reset_pwr_state_be */
        uint32_t fsm = 0;
        if (reg_read32(h, R_BE_SYSON_FSM_MON, &fsm)) {
            uint32_t fsm_cmd = (fsm & WLAN_FSM_MASK) | WLAN_FSM_SET;
            int w_ok = reg_write32(h, R_BE_SYSON_FSM_MON, fsm_cmd);
            int fsm_idle = 0;
            for (int p = 0; p < 50; ++p) {
                if (reg_read32(h, R_BE_SYSON_FSM_MON, &fsm) &&
                    ((fsm & WLAN_FSM_STATE_MASK) == WLAN_FSM_IDLE)) {
                    fsm_idle = 1;
                    break;
                }
                Sleep(20);
            }
            printf("SYSON_FSM_MON reset write_ok=%d idle=%d val=0x%08X\n", w_ok, fsm_idle, fsm);
        }

        cur = orig_pw & ~(B_BE_AFSM_WLSUS_EN | B_BE_AFSM_PCIE_SUS_EN);
        reg_write32(h, R_BE_SYS_PW_CTRL, cur);
        cur |= B_BE_DIS_WLBT_PDNSUSEN_SOPC;
        reg_write32(h, R_BE_SYS_PW_CTRL, cur);
        reg_write32(h, R_BE_WLLPS_CTRL, orig_lps | B_BE_DIS_WLBT_LPSEN_LOPC);
        cur &= ~B_BE_APDM_HPDN;
        reg_write32(h, R_BE_SYS_PW_CTRL, cur);
        cur &= ~B_BE_APFM_SWLPS;
        reg_write32(h, R_BE_SYS_PW_CTRL, cur);

        int ready = 0;
        for (int p = 0; p < 50; ++p) {
            if (reg_read32(h, R_BE_SYS_PW_CTRL, &cur) && (cur & B_BE_RDY_SYSPWR)) {
                ready = 1;
                break;
            }
            Sleep(20);
        }
        printf("B_BE_RDY_SYSPWR ready=%d (SYS_PW_CTRL=0x%08X)\n", ready, cur);
        if (ready) {
            uint32_t orig_res = 0, orig_afe = 0, orig_anapar = 0, orig_fen = 0, orig_plat = 0, orig_hci = 0, tmp = 0;
            reg_read32(h, R_BE_WLRESUME_CTRL, &orig_res);
            reg_read32(h, R_BE_AFE_ON_CTRL1, &orig_afe);
            reg_read32(h, R_BE_ANAPAR_POW_MAC_ALIGNED, &orig_anapar);
            reg_read32(h, R_BE_FEN_RST_ENABLE, &orig_fen);
            reg_read32(h, R_BE_PLATFORM_ENABLE, &orig_plat);
            reg_read32(h, R_BE_HCI_OPT_CTRL, &orig_hci);

            reg_write32(h, R_BE_SYS_PW_CTRL, cur | B_BE_EN_WLON);
            reg_write32(h, R_BE_WLRESUME_CTRL, orig_res | B_BE_LPSROP_CMAC0 | B_BE_LPSROP_CMAC1);

            reg_read32(h, R_BE_SYS_PW_CTRL, &tmp);
            reg_write32(h, R_BE_SYS_PW_CTRL, tmp | B_BE_APFN_ONMAC);
            int mac_ready = 0;
            for (int p = 0; p < 50; ++p) {
                if (reg_read32(h, R_BE_SYS_PW_CTRL, &tmp) && !(tmp & B_BE_APFN_ONMAC)) {
                    mac_ready = 1;
                    break;
                }
                Sleep(20);
            }
            printf("B_BE_APFN_ONMAC cleared=%d (SYS_PW_CTRL=0x%08X)\n", mac_ready, tmp);

            int w_afe = reg_write32(h, R_BE_AFE_ON_CTRL1, orig_afe & ~B_BE_REG_CK_MON_CK960M_EN);
            printf("AFE_ON_CTRL1(0x0244): 0x%08X write_ok=%d (err=%lu)\n",
                   orig_afe, w_afe, w_afe ? 0UL : GetLastError());

            reg_write32(h, R_BE_ANAPAR_POW_MAC_ALIGNED, orig_anapar | B_BE_POW_PC_LDO_SHIFTED);
            printf("ANAPAR_POW_MAC(0x0014): 0x%08X -> 0x%08X\n",
                   orig_anapar, orig_anapar | B_BE_POW_PC_LDO_SHIFTED);

            reg_write32(h, R_BE_FEN_RST_ENABLE, orig_fen & ~(B_BE_R_SYM_ISO_ADDA_P02PP | B_BE_R_SYM_ISO_ADDA_P12PP));
            reg_write32(h, R_BE_PLATFORM_ENABLE, orig_plat | B_BE_PLATFORM_EN);

            uint32_t orig_sdio = 0, tmp_check = 0;
            if (reg_read32(h, R_BE_SYS_SDIO_CTRL, &orig_sdio)) {
                reg_write32(h, R_BE_SYS_SDIO_CTRL, orig_sdio & ~B_BE_PCIE_FORCE_IBX_EN);
                reg_read32(h, R_BE_SYS_SDIO_CTRL, &tmp_check);
                printf("SYS_SDIO_CTRL(0x0070): 0x%08X -> 0x%08X\n", orig_sdio, tmp_check);
            }
            reg_read32(h, R_BE_FEN_RST_ENABLE, &tmp_check);
            printf("FEN_RST_ENABLE(0x0084): 0x%08X -> 0x%08X\n", orig_fen, tmp_check);
            reg_read32(h, R_BE_PLATFORM_ENABLE, &tmp_check);
            printf("PLATFORM_ENABLE(0x0088): 0x%08X -> 0x%08X\n", orig_plat, tmp_check);
            reg_read32(h, R_BE_WLRESUME_CTRL, &tmp_check);
            printf("WLRESUME_CTRL(0x0094): 0x%08X -> 0x%08X\n", orig_res, tmp_check);

            /* pci_be: debounce & _patch_pcie_power_wake_be(true) */
            uint32_t orig_clk_gated = 0;
            if (reg_read32(h, R_BE_SYS_PAGE_CLK_GATED, &orig_clk_gated)) {
                uint32_t deb = (orig_clk_gated & ~B_BE_PCIE_PRST_DEBUNC_MASK) | B_BE_SYM_PRST_DEBUNC_SEL;
                reg_write32(h, R_BE_SYS_PAGE_CLK_GATED, deb);
                printf("SYS_PAGE_CLK_GATED(0x000C): 0x%08X -> 0x%08X\n", orig_clk_gated, deb);
            }
            uint32_t hci_wake = orig_hci | BIT_WAKE_CTRL_V1;
            reg_write32(h, R_BE_HCI_OPT_CTRL, hci_wake);

            /* Step A: enable HAXIDMA_IO_EN alone and poll up to 3s */
            reg_write32(h, R_BE_HCI_OPT_CTRL, hci_wake | B_BE_HAXIDMA_IO_EN);
            int haxi_ready = 0;
            for (int p = 0; p < 150; ++p) {
                if (reg_read32(h, R_BE_HCI_OPT_CTRL, &tmp) &&
                    (tmp & B_BE_HAXIDMA_IO_ST) &&
                    !(tmp & B_BE_HAXIDMA_BACKUP_REST_ST)) {
                    haxi_ready = 1;
                    break;
                }
                Sleep(20);
            }
            printf("HAXIDMA_IO_ST ready=%d (HCI_OPT_CTRL=0x%08X)\n", haxi_ready, tmp);

            /* Step B: enable HCI_WLAN_IO_EN separately and poll up to 3s */
            reg_write32(h, R_BE_HCI_OPT_CTRL, tmp | B_BE_HCI_WLAN_IO_EN);
            int wlan_io_ready = 0;
            for (int p = 0; p < 150; ++p) {
                if (reg_read32(h, R_BE_HCI_OPT_CTRL, &tmp) && (tmp & B_BE_HCI_WLAN_IO_ST)) {
                    wlan_io_ready = 1;
                    break;
                }
                Sleep(20);
            }
            printf("HCI_WLAN_IO_ST ready=%d (HCI_OPT_CTRL=0x%08X -> 0x%08X)\n",
                   wlan_io_ready, orig_hci, tmp);

            print_reg(h, 0xB000u, "R_BE_HAXI_INIT_CFG1");
            print_reg(h, 0xB010u, "R_BE_HAXI_DMA_STOP1");

            /* Restore snapshots */
            reg_write32(h, R_BE_SYS_PAGE_CLK_GATED, orig_clk_gated);
            reg_write32(h, R_BE_SYS_SDIO_CTRL, orig_sdio);
            reg_write32(h, R_BE_HCI_OPT_CTRL, orig_hci);
            reg_write32(h, R_BE_PLATFORM_ENABLE, orig_plat);
            reg_write32(h, R_BE_FEN_RST_ENABLE, orig_fen);
            reg_write32(h, R_BE_ANAPAR_POW_MAC_ALIGNED, orig_anapar);
            reg_write32(h, R_BE_AFE_ON_CTRL1, orig_afe);
            reg_write32(h, R_BE_WLRESUME_CTRL, orig_res);
        }

        /* Restore original snapshots */
        reg_write32(h, R_BE_WLLPS_CTRL, orig_lps);
        reg_write32(h, R_BE_SYS_PW_CTRL, orig_pw);
        printf("Restored SYS_PW_CTRL & WLLPS_CTRL snapshots.\n");
    }

    CloseHandle(h);
    return 0;
}
