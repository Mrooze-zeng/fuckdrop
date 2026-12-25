# 一键清理脚本：从系统信任存储移除 fuckdrop 本地一次性 UMDF 签名证书。
param(
    [switch]$DryRun
)

$ErrorActionPreference = "Continue"
$subject = "CN=fuckdrop Local UMDF Proxy"
$stores = @("Cert:\LocalMachine\TrustedPublisher", "Cert:\LocalMachine\Root", "Cert:\CurrentUser\My")

foreach ($store in $stores) {
    $certs = Get-ChildItem $store -ErrorAction SilentlyContinue | Where-Object { $_.Subject -eq $subject }
    foreach ($c in $certs) {
        if ($DryRun) {
            Write-Host "[DRY-RUN] 将移除: $store\$($c.Thumbprint) ($($c.Subject))"
        } else {
            Remove-Item "$store\$($c.Thumbprint)" -Force -ErrorAction SilentlyContinue
            Write-Host "已移除: $store\$($c.Thumbprint)"
        }
    }
}
Write-Host "检查完成。"
