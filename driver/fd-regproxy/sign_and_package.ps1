# 离线生成 fd_regproxy.cat 并使用本地测试证书签名。
# 安全保证：仅输出到 $OutDir，绝不安装证书到系统信任区、绝不安装驱动、绝不影响 VPN。
param(
    [string]$DriverSrcDir = (Split-Path -Parent $MyInvocation.MyCommand.Path),
    [string]$DllPath = (Join-Path $env:TEMP "fuckdrop-wdk-out\fd_regproxy.dll"),
    [string]$OutDir = (Join-Path $env:TEMP "fuckdrop-wdk-signed")
)

$ErrorActionPreference = "Stop"

$inf2cat = "C:\Program Files (x86)\Windows Kits\10\bin\10.0.28000.0\x86\Inf2Cat.exe"
$signtool = "C:\Program Files (x86)\Windows Kits\10\bin\10.0.28000.0\x64\signtool.exe"

if (-not (Test-Path $inf2cat)) { throw "未找到 Inf2Cat.exe: $inf2cat" }
if (-not (Test-Path $signtool)) { throw "未找到 signtool.exe: $signtool" }
if (-not (Test-Path $DllPath)) { throw "未找到 fd_regproxy.dll，请先运行 build_umdf.ps1" }

if (Test-Path $OutDir) { Remove-Item $OutDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Copy-Item $DllPath (Join-Path $OutDir "fd_regproxy.dll") -Force
Copy-Item (Join-Path $DriverSrcDir "fd_regproxy.inf") (Join-Path $OutDir "fd_regproxy.inf") -Force

Write-Host "== [1/3] 生成 fd_regproxy.cat =="
& $inf2cat /driver:$OutDir /os:10_X64 /verbose
if ($LASTEXITCODE -ne 0) {
    throw "Inf2Cat 失败，退出码: $LASTEXITCODE"
}

Write-Host "== [2/3] 生成仅存于当前用户的临时测试签名证书 =="
$cert = New-SelfSignedCertificate `
    -Type CodeSigningCert `
    -Subject "CN=fuckdrop Local Test Driver" `
    -CertStoreLocation "Cert:\CurrentUser\My" `
    -NotAfter (Get-Date).AddYears(1)

$cerPath = Join-Path $OutDir "fuckdrop-test.cer"
Export-Certificate -Cert $cert -FilePath $cerPath | Out-Null

Write-Host "== [3/3] 签名 fd_regproxy.dll 与 fd_regproxy.cat =="
& $signtool sign /fd SHA256 /sha1 $cert.Thumbprint (Join-Path $OutDir "fd_regproxy.dll")
if ($LASTEXITCODE -ne 0) { throw "signtool 签名 dll 失败" }
& $signtool sign /fd SHA256 /sha1 $cert.Thumbprint (Join-Path $OutDir "fd_regproxy.cat")
if ($LASTEXITCODE -ne 0) { throw "signtool 签名 cat 失败" }

Write-Host "`n测试签名驱动包生成完成（未安装到系统，不影响 VPN）:"
Write-Host "  目录: $OutDir"
Write-Host "  证书指纹: $($cert.Thumbprint)"
Write-Host "  公钥文件: $cerPath"
