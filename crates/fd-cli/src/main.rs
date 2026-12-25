use std::env;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use fd_awdl::{AwScheduler, AwdlTlv, PeerEntry, PeerTable, TlvType};
use fd_core::{
    JournalEntry, RadioLifecycle, RecoveryJournal, RegisterWhitelist, RouteRequest,
    TakeoverTransition, TransportMode,
};
use fd_radio::{BackendRegistry, MockRadioBackend, RadioBackend, RadioFrame};
use fd_service::{RecoveryWatchdog, ServiceRequest, handle_request};
use fd_transport::{
    DiscoveredPeer, TlsLanServer, announce_once, build_client_config, build_server_config,
    discover_peers, from_hex_32, load_or_generate_identity, send_file_tls, to_hex,
};
use fd_win_takeover::{
    RTL8922AE_HW_ID, RTL8922AE_SERVICE, TakeoverController, TakeoverDriver, probe_wifi_adapters,
    rtl8922ae_default_spec,
};
use fd_usb_winusb::{probe_usb_adapters, supported_adapters};

fn default_state_dir() -> PathBuf {
    env::temp_dir().join("fuckdrop")
}

fn default_journal_path() -> PathBuf {
    default_state_dir().join("radio_state.journal")
}

fn default_identity_paths() -> (PathBuf, PathBuf) {
    let dir = default_state_dir();
    (dir.join("cert.pem"), dir.join("key.pem"))
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let mut i = 0;
    while i + 1 < args.len() {
        if args[i] == name {
            return Some(&args[i + 1]);
        }
        i += 1;
    }
    None
}

fn print_usage() {
    println!("fuckdrop CLI (Rust safe architecture)");
    println!("用法:");
    println!("  fd-cli status                                 查看后端状态与默认策略");
    println!("  fd-cli doctor                                 执行安全白名单与状态健康检查");
    println!("  fd-cli route [--same-lan] [--want-native-airdrop] [--wifi-aware] [--allow-takeover]");
    println!("  fd-cli fingerprint                            生成/查看本机 TLS 证书 SHA-256 指纹");
    println!("  fd-cli discover [--timeout-ms 1500]           通过 mDNS 发现局域网 _fuckdrop._tcp.local 节点");
    println!("  fd-cli recv [--bind 0.0.0.0:53318] [--save-dir ./recv] [--announce-ip <IP>]");
    println!("  fd-cli send --to <IP:PORT> --file <PATH> [--pin <SHA256_HEX>]");
    println!("  fd-cli sim                                    运行 MockRadio + AWDL + 看门狗仿真");
    println!("  fd-cli takeover-plan                          查看本机 RTL8922AE 接管与恢复计划 (只读)");
    println!("  fd-cli takeover-sim                           演练 RTL8922AE 故障注入与自动回滚");
    println!("  fd-cli usb-probe                              只读扫描本机兼容的专用 USB 网卡 (WinUSB)");
    println!("  fd-cli recover                                检查并恢复崩溃遗留的网卡接管日志");
}

fn cmd_status() {
    let reg = BackendRegistry::default_probe();
    println!("== 传输/无线后端列表 ==");
    for b in reg.list() {
        println!(
            "- [{}] {} ({}) | {} Mbps | 需授权={} | {}",
            if b.available { "可用" } else { "未接入" },
            b.label,
            b.mode.as_str(),
            b.estimated_mbps,
            b.requires_user_consent,
            b.note
        );
    }
}

fn cmd_doctor() {
    let reg = BackendRegistry::default_probe();
    let wl = RegisterWhitelist::with_default_profiles();
    let status = handle_request(ServiceRequest::QueryStatus, &reg, &wl).unwrap();
    let ok_reg = handle_request(
        ServiceRequest::ValidateRegisterAccess {
            hardware_id: "PCI\\VEN_8086&DEV_2725".to_string(),
            bar_index: 0,
            offset: 0x20,
            width: 4,
            is_write: true,
        },
        &reg,
        &wl,
    )
    .unwrap();
    let denied_reg = handle_request(
        ServiceRequest::ValidateRegisterAccess {
            hardware_id: "PCI\\VEN_8086&DEV_2725".to_string(),
            bar_index: 0,
            offset: 0x9000,
            width: 4,
            is_write: true,
        },
        &reg,
        &wl,
    )
    .unwrap();

    println!("服务状态: {status:?}");
    println!("白名单放行测试: {ok_reg:?}");
    println!("越界拦截测试: {denied_reg:?}");

    let journal = RecoveryJournal::new(default_journal_path());
    match journal.read() {
        Ok(Some(e)) => println!(
            "发现未清理的恢复日志: device={} phase={} (建议执行 fd-cli recover)",
            e.device_id,
            e.phase.as_str()
        ),
        Ok(None) => println!("恢复日志检查: 干净，无遗留接管事务"),
        Err(e) => println!("恢复日志异常: {e}"),
    }
}

fn cmd_fingerprint() {
    let (cert_path, key_path) = default_identity_paths();
    let (_, _, fp) = load_or_generate_identity(&cert_path, &key_path, "fuckdrop.local").unwrap();
    println!("证书路径: {}", cert_path.display());
    println!("SHA-256 指纹: {}", to_hex(&fp));
}

fn cmd_discover(args: &[String]) {
    let timeout_ms = flag_value(args, "--timeout-ms")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(1500);
    match discover_peers(Duration::from_millis(timeout_ms)) {
        Ok(peers) if peers.is_empty() => {
            println!("在 {timeout_ms}ms 内未发现局域网 _fuckdrop._tcp.local 节点");
        }
        Ok(peers) => {
            println!("发现 {} 个节点:", peers.len());
            for p in peers {
                println!(
                    "- {} ({}:{}) fp={}",
                    p.instance_name, p.ip, p.port, p.fingerprint_hex
                );
            }
        }
        Err(e) => println!("mDNS 发现失败: {e}"),
    }
}

fn cmd_recv(args: &[String]) {
    let bind_addr: SocketAddr = flag_value(args, "--bind")
        .unwrap_or("0.0.0.0:53318")
        .parse()
        .expect("非法的 --bind 地址");
    let save_dir = PathBuf::from(flag_value(args, "--save-dir").unwrap_or("./recv"));
    let (cert_path, key_path) = default_identity_paths();
    let (certs, key, fp) =
        load_or_generate_identity(&cert_path, &key_path, "fuckdrop.local").unwrap();
    let fp_hex = to_hex(&fp);

    let server_cfg = build_server_config(certs, key).unwrap();
    let server = TlsLanServer::bind(bind_addr, server_cfg).unwrap();
    let local_addr = server.local_addr().unwrap();

    println!("TLS 加密接收服务已启动: {local_addr}");
    println!("保存目录: {}", save_dir.display());
    println!("本机 SHA-256 指纹: {fp_hex}");

    if let Some(ip_str) = flag_value(args, "--announce-ip") {
        if let Ok(ip) = ip_str.parse::<Ipv4Addr>() {
            let peer = DiscoveredPeer {
                instance_name: "fuckdrop-node".to_string(),
                host: "fuckdrop-node.local".to_string(),
                ip,
                port: local_addr.port(),
                fingerprint_hex: fp_hex,
            };
            match announce_once(&peer) {
                Ok(()) => println!("已发送 mDNS 服务公告: {}:{}", peer.ip, peer.port),
                Err(e) => println!("mDNS 公告发送失败（不影响 TCP 接收）: {e}"),
            }
        }
    }

    match server.accept_one(&save_dir) {
        Ok((path, bytes)) => {
            println!("接收成功并已通过 SHA-256 校验: {} ({bytes} 字节)", path.display());
        }
        Err(e) => {
            println!("接收未完成: {e}");
        }
    }
}

fn cmd_send(args: &[String]) {
    let to: SocketAddr = flag_value(args, "--to")
        .expect("必须指定 --to <IP:PORT>")
        .parse()
        .expect("非法的 --to 地址");
    let file_path = Path::new(flag_value(args, "--file").expect("必须指定 --file <PATH>"));
    let expected_fp = match flag_value(args, "--pin") {
        Some(hex) => Some(from_hex_32(hex).expect("非法的 --pin SHA-256 十六进制指纹")),
        None => {
            println!("警告: 未指定 --pin，当前处于局域网初次配对模式（TOFU）");
            None
        }
    };

    let client_cfg = build_client_config(expected_fp).unwrap();
    match send_file_tls(to, file_path, client_cfg) {
        Ok(resumed_from) => {
            println!(
                "TLS 发送成功并已通过 SHA-256 校验: {} (断点续传起始偏移={} 字节)",
                file_path.display(),
                resumed_from
            );
        }
        Err(e) => println!("发送失败: {e}"),
    }
}

fn cmd_route(args: &[String]) {
    let reg = BackendRegistry::default_probe();
    let wl = RegisterWhitelist::with_default_profiles();
    let req = RouteRequest {
        peer_on_same_lan: args.iter().any(|a| a == "--same-lan"),
        want_native_airdrop_popup: args.iter().any(|a| a == "--want-native-airdrop"),
        peer_supports_wifi_aware: args.iter().any(|a| a == "--wifi-aware"),
        allow_builtin_takeover: args.iter().any(|a| a == "--allow-takeover"),
    };
    match handle_request(ServiceRequest::DecideRoute(req), &reg, &wl) {
        Ok(resp) => println!("路由决策: {resp:?}"),
        Err(e) => println!("路由失败: {e}"),
    }
}

fn cmd_sim() {
    println!("== 运行无硬件全链路仿真 ==");
    let mut radio = MockRadioBackend::new("mock-usb-0", TransportMode::DedicatedUsbAwdl);
    radio.start().unwrap();

    let scheduler = AwScheduler::new();
    let ch = scheduler.channel_for_slot(1);
    radio.set_channel(ch).unwrap();

    let tlv = AwdlTlv::new(TlvType::ChannelSequence, vec![6, 44, 149]);
    let frame = RadioFrame {
        channel: ch,
        rssi_dbm: -42,
        timestamp_us: scheduler.slot_duration_us(),
        payload: tlv.encode().unwrap(),
    };
    radio.send_frame(&frame).unwrap();

    let mut peers = PeerTable::new();
    peers.upsert(PeerEntry {
        mac: [0x02, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE],
        name: "Simulated iPhone".to_string(),
        last_seen_ms: 100,
        rssi_dbm: -42,
        preferred_channel: ch,
    });

    // 仿真一次受日志保护的接管与正常归还
    let mut lc = RadioLifecycle::new("PCI\\VEN_8086&DEV_2725", "Netwtw10");
    let journal = RecoveryJournal::new(default_journal_path());
    lc.apply(TakeoverTransition::SaveCheckpoint).unwrap();
    journal
        .write(&JournalEntry::from_lifecycle(&lc, "sim_start"))
        .unwrap();
    lc.apply(TakeoverTransition::UnbindOriginalDriver).unwrap();
    lc.apply(TakeoverTransition::AttachProxy).unwrap();
    lc.apply(TakeoverTransition::StartRadio).unwrap();
    lc.apply(TakeoverTransition::BeginRelease).unwrap();
    lc.apply(TakeoverTransition::CompleteRelease).unwrap();
    journal.clear().unwrap();
    radio.stop().unwrap();

    println!(
        "仿真完成: tx_frames={} current_channel={} peers={} lifecycle={}",
        radio.tx_log().len(),
        radio.current_channel().number(),
        peers.len(),
        lc.phase.as_str()
    );
}

const DEFAULT_RTL8922AE_INSTANCE: &str =
    "PCI\\VEN_10EC&DEV_8922&SUBSYS_00000000&REV_01\\000000000000000000";

fn cmd_takeover_plan() {
    let probed = probe_wifi_adapters().unwrap_or_default();
    let instance_id = probed
        .iter()
        .find(|a| a.hardware_id.eq_ignore_ascii_case(RTL8922AE_HW_ID))
        .map(|a| a.instance_id.as_str())
        .unwrap_or(DEFAULT_RTL8922AE_INSTANCE);
    let source_label = if probed.is_empty() {
        "默认配置 (非 Windows 或未探测到)"
    } else {
        "实时 PnP 探测"
    };

    let spec = rtl8922ae_default_spec(instance_id);
    println!("== 目标内置网卡 ({source_label}) ==");
    println!("名称: {}", spec.adapter.friendly_name);
    println!("硬件 ID: {}", spec.adapter.hardware_id);
    println!("实例 ID: {}", spec.adapter.instance_id);
    println!("原厂驱动服务: {}", spec.adapter.original_service);
    println!("候选固件: {}", spec.firmware_candidates.join(", "));
    println!("并发 STA: {}", spec.supports_concurrent_sta);
    println!("\n== 接管步骤 (Dry-Run) ==");
    for (i, s) in spec.takeover_steps().iter().enumerate() {
        println!("{}. {} {} — {}", i + 1, s.program, s.args.join(" "), s.description);
    }
    println!("\n== 逆序恢复步骤 (防 Code 10) ==");
    for (i, s) in spec.recovery_steps().iter().enumerate() {
        println!("{}. {} {} — {}", i + 1, s.program, s.args.join(" "), s.description);
    }
    println!("\n== 安全约束 ==");
    for n in spec.notes {
        println!("- {n}");
    }
}

struct DryRunDriver {
    fail_radio: bool,
}

impl TakeoverDriver for DryRunDriver {
    fn save_checkpoint(&mut self, device_id: &str, original_driver: &str) -> fd_core::FdResult<()> {
        println!("[dry-run] save_checkpoint device={device_id} driver={original_driver}");
        Ok(())
    }
    fn unbind_original_driver(&mut self, device_id: &str) -> fd_core::FdResult<()> {
        println!("[dry-run] unbind_original_driver device={device_id}");
        Ok(())
    }
    fn attach_proxy(&mut self, device_id: &str) -> fd_core::FdResult<()> {
        println!("[dry-run] attach_proxy device={device_id} (whitelist enabled)");
        Ok(())
    }
    fn start_radio(&mut self, device_id: &str) -> fd_core::FdResult<()> {
        if self.fail_radio {
            println!("[dry-run] start_radio FAILED (injected fault) device={device_id}");
            return Err(fd_core::FdError::Backend("模拟 rtw8922a 固件启动异常".to_string()));
        }
        println!("[dry-run] start_radio OK device={device_id}");
        Ok(())
    }
    fn execute_recovery_step(&mut self, device_id: &str, step: &str) -> fd_core::FdResult<()> {
        println!("[watchdog] device={device_id} execute={step}");
        Ok(())
    }
    fn verify_adapter_online(&mut self, device_id: &str) -> fd_core::FdResult<()> {
        println!("[dry-run] verify_adapter_online OK device={device_id}");
        Ok(())
    }
}

fn cmd_takeover_sim() {
    println!("== 演练 RTL8922AE 按需接管 + 故障自动回滚 ==");
    let journal = RecoveryJournal::new(default_journal_path());
    let ctrl = TakeoverController::new(journal, RegisterWhitelist::with_default_profiles());
    let mut driver = DryRunDriver { fail_radio: true };
    let outcome = ctrl
        .run_session(
            RTL8922AE_HW_ID,
            DEFAULT_RTL8922AE_INSTANCE,
            RTL8922AE_SERVICE,
            4 * 1024 * 1024,
            &mut driver,
            || Ok(()),
        )
        .unwrap();
    println!(
        "演练结果: entered_radio_active={} rolled_back={} final_phase={} recovery_steps={}",
        outcome.entered_radio_active,
        outcome.rolled_back,
        outcome.final_phase,
        outcome.executed_recovery_steps.join(" -> ")
    );
}

fn cmd_usb_probe() {
    println!("== 兼容专用 USB 网卡参考清单 (免关 Secure Boot / 微软自带 WinUSB) ==");
    for a in supported_adapters() {
        println!("- {:04X}:{:04X} {} — {}", a.vid, a.pid, a.chipset, a.example_model);
    }
    println!("\n== 本机当前已插入的 USB 无线网卡 (只读扫描) ==");
    match probe_usb_adapters() {
        Ok(list) if list.is_empty() => {
            println!("未检测到已插入的兼容 USB 无线网卡（主网卡与 VPN 不受任何影响）。");
        }
        Ok(list) => {
            for d in list {
                let winusb_tag = if d.is_winusb_bound() { "已绑 WinUSB" } else { "未绑 WinUSB" };
                println!(
                    "- [{}] {:04X}:{:04X} {} (service={}) {}",
                    winusb_tag, d.vid, d.pid, d.friendly_name, d.service, d.instance_id
                );
            }
        }
        Err(e) => println!("扫描失败: {e}"),
    }
}

fn cmd_recover() {
    let journal = RecoveryJournal::new(default_journal_path());
    let wd = RecoveryWatchdog::new(journal);
    let report = wd
        .recover_if_needed(|device, step| {
            println!("[watchdog] device={device} execute={step}");
            Ok(())
        })
        .unwrap();
    if report.had_dirty_state {
        println!(
            "恢复完成: device={:?} from={:?} steps={}",
            report.device_id,
            report.previous_phase,
            report.executed_steps.len()
        );
    } else {
        println!("无需恢复: 当前无脏状态接管日志");
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let Some(cmd) = args.get(1).map(|s| s.as_str()) else {
        print_usage();
        return;
    };

    match cmd {
        "status" => cmd_status(),
        "doctor" => cmd_doctor(),
        "route" => cmd_route(&args[2..]),
        "fingerprint" => cmd_fingerprint(),
        "discover" => cmd_discover(&args[2..]),
        "recv" => cmd_recv(&args[2..]),
        "send" => cmd_send(&args[2..]),
        "sim" => cmd_sim(),
        "takeover-plan" => cmd_takeover_plan(),
        "takeover-sim" => cmd_takeover_sim(),
        "usb-probe" => cmd_usb_probe(),
        "recover" => cmd_recover(),
        _ => print_usage(),
    }
}
