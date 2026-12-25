# fuckdrop UMDF 2.33 本地一次性证书签名脚本（免关 Secure Boot / 免开 testsigning）
#
# 机制说明（与 nekodrop winawdl_regproxy 同款原理）：
#   1. 仅针对 UMDF 用户态代理驱动（非 .sys 内核驱动）；
#   2. 临时生成一次性代码签名证书，签署 fd_regproxy.dll 与 fd_regproxy.cat；
#   3. 仅导入公钥 (.cer) 到 LocalMachine\TrustedPublisher 与 LocalMachine\Root；
#   4. 在 finally 块中强制立即销毁私钥，防止私钥被其他程序滥用。
#
# 安全默认：默认 DryRun，不会改动系统证书库、不会安装驱动、不会影响 VPN。
param(
    [string]$DriverSrcDir = (Split-Path -Parent $MyInvocation.MyCommand.Path),
    [string]$DllPath = (Join-Path $env:TEMP "fuckdrop-wdk-out\fd_regproxy.dll"),
    [string]$OutDir = (Join-Path $env:TEMP "fuckdrop-wdk-signed"),
    [switch]$IUnderstandRiskAndTrustCert,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$effectiveDryRun = $DryRun -or (-not $IUnderstandRiskAndTrustCert)

$subject = "CN=fuckdrop Local UMDF Proxy"
$inf2cat = "C:\Program Files (x86)\Windows Kits\10\bin\10.0.28000.0\x86\Inf2Cat.exe"
$signtool = "C:\Program Files (x86)\Windows Kits\10\bin\10.0.28000.0\x64\signtool.exe"

Write-Host "fuckdrop UMDF 本地一次性证书签名工具"
Write-Host "模式: $(if ($effectiveDryRun) { 'DryRun (只读预演，不修改系统证书或 VPN)' } else { 'LIVE (将导入公钥到系统信任区并立即销毁私钥)' })"

if ($effectiveDryRun) {
    Write-Host "[DRY-RUN] 1. 将在 CurrentUser\My 生成一次性代码签名证书: $subject"
    Write-Host "[DRY-RUN] 2. 将导出公钥 .cer 并导入 LocalMachine\TrustedPublisher 与 LocalMachine\Root"
    Write-Host "[DRY-RUN] 3. 将运行 Inf2Cat 生成 fd_regproxy.cat 并用 signtool 签署 dll/cat"
    Write-Host "[DRY-RUN] 4. 将在 finally 中立即删除私钥 (不留私钥)"
    Write-Host "[DRY-RUN] 5. 不会自动安装驱动到正在运行的网卡，不影响 VPN。"
    Write-Host "如需实际执行，请在管理员 PowerShell 中显式传入 -IUnderstandRiskAndTrustCert。"
    exit 0
}

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    throw "实际导入系统证书需要管理员权限，请以管理员身份运行 PowerShell。"
}

if (-not (Test-Path $inf2cat)) { throw "未找到 Inf2Cat.exe: $inf2cat" }
if (-not (Test-Path $signtool)) { throw "未找到 signtool.exe: $signtool" }
if (-not (Test-Path $DllPath)) { throw "未找到 fd_regproxy.dll，请先运行 build_umdf.ps1" }

if (Test-Path $OutDir) { Remove-Item $OutDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
Copy-Item $DllPath (Join-Path $OutDir "fd_regproxy.dll") -Force
Copy-Item (Join-Path $DriverSrcDir "fd_regproxy.inf") (Join-Path $OutDir "fd_regproxy.inf") -Force

$cert = $null
try {
    Write-Host "== [1/4] 生成一次性代码签名证书 =="
    $cert = New-SelfSignedCertificate `
        -Type CodeSigningCert `
        -Subject $subject `
        -CertStoreLocation "Cert:\CurrentUser\My" `
        -KeyExportPolicy NonExportable `
        -NotAfter (Get-Date).AddYears(1)

    $cerPath = Join-Path $OutDir "fuckdrop-local-umdf.cer"
    Export-Certificate -Cert $cert -FilePath $cerPath | Out-Null

    Write-Host "== [2/4] 生成 fd_regproxy.cat =="
    & $inf2cat /driver:$OutDir /os:10_X64 /verbose
    if ($LASTEXITCODE -ne 0) { throw "Inf2Cat 失败，退出码: $LASTEXITCODE" }

    Write-Host "== [3/4] 签署 fd_regproxy.dll 与 fd_regproxy.cat =="
    & $signtool sign /fd SHA256 /sha1 $cert.Thumbprint (Join-Path $OutDir "fd_regproxy.dll")
    if ($LASTEXITCODE -ne 0) { throw "signtool 签名 dll 失败" }
    & $signtool sign /fd SHA256 /sha1 $cert.Thumbprint (Join-Path $OutDir "fd_regproxy.cat")
    if ($LASTEXITCODE -ne 0) { throw "signtool 签名 cat 失败" }

    Write-Host "== [4/4] 仅导入公钥 (.cer) 到系统受信任存储 =="
    Import-Certificate -FilePath $cerPath -CertStoreLocation "Cert:\LocalMachine\TrustedPublisher" | Out-Null
    Import-Certificate -FilePath $cerPath -CertStoreLocation "Cert:\LocalMachine\Root" | Out-Null

    Write-Host "完成！已签名目录: $OutDir"
    Write-Host "证书指纹: $($cert.Thumbprint)（如需撤销，随时运行 remove_local_cert.ps1）"
}
finally {
    if ($cert -and (Test-Path "Cert:\CurrentUser\My\$($cert.Thumbprint)")) {
        Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -Force -ErrorAction SilentlyContinue
        Write-Host "已强制销毁一次性签名私钥，无私钥残留。"
    }
}
