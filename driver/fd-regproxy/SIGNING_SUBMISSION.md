# `fd_regproxy` 微软正式签名（免关 Secure Boot）提交流程

目标：在保持 **`Secure Boot = True`** 且**不开启 `testsigning`** 的前提下，让 Windows 信任并加载受白名单约束的 `fd_regproxy.dll`（UMDF 2.33）。

## 前置外部条件（需自行准备）
1. **EV 代码签名证书**（支持 Microsoft Hardware Developer Program 注册的 CA 签发）。
2. **Microsoft Partner Center 硬件开发者账号**（使用 EV 证书完成身份验证）。

## 提交步骤
1. **离线编译驱动产物**（已完成，可复跑）：
   ```powershell
   powershell -ExecutionPolicy Bypass -File driver\fd-regproxy\build_umdf.ps1
   ```
2. **使用 WDK `InfVerif.exe` 校验 INF**：
   ```powershell
   & "C:\Program Files (x86)\Windows Kits\10\Tools\10.0.28000.0\x64\infverif.exe" /v /u driver\fd-regproxy\fd_regproxy.inf
   ```
3. **打包 `.cab` 提交包**：
   ```powershell
   makecab /f driver\fd-regproxy\fd_regproxy.ddf
   ```
4. **用 EV 证书签名 `.cab` 文件**（替换 `<EV_CERT_THUMBPRINT>`）：
   ```powershell
   & "C:\Program Files (x86)\Windows Kits\10\bin\10.0.28000.0\x64\signtool.exe" sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /sha1 <EV_CERT_THUMBPRINT> disk1\fd_regproxy_submission.cab
   ```
5. **上传到 Partner Center 申请签名**：
   - **Attestation Signing（证明签名）**：上传 `.cab` 即可快速获得微软签名（仅支持 Windows 10/11，无需跑全套 HLK，最适合快速落地）。
   - **WHQL 签名**：需按 HLK 测试套件通过硬件兼容性认证。
6. **回填微软签名产物**：
   - 下载签名后的 `.cat`、`fd_regproxy.dll`、`fd_regproxy.inf` 替换进发布包 `driver\fd-regproxy\` 目录；
   - 保留 `scripts\restore-normal-driver.ps1` 作为随时回退原厂 `rtwlane711` 的兜底手段。

> 重要提示：在正式申请微软签名前，请先完成 `REAL_HARDWARE_CHECKLIST.md` 中的真实 `R_BE_*` 寄存器偏移对齐，避免反复重签。
