# 从官方 linux-firmware GitLab 镜像下载 Realtek RTL8922AE 固件 (只读下载，不影响驱动与 VPN)
# 内置防误判校验：拒绝小于 64 KiB 或以 HTML 开头的响应。
param(
    [string]$OutDir = (Join-Path $env:TEMP "fuckdrop\firmware"),
    [string]$Url = "https://gitlab.com/kernel-firmware/linux-firmware/-/raw/main/rtw89/rtw8922a_fw.bin"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$outFile = Join-Path $OutDir "rtw8922a_fw.bin"
Write-Host "正在下载: $Url"
Invoke-WebRequest -Uri $Url -OutFile $outFile -UseBasicParsing

$info = Get-Item $outFile
$bytes = [System.IO.File]::ReadAllBytes($outFile)
$prefix = [System.Text.Encoding]::ASCII.GetString($bytes[0..([Math]::Min(15, $bytes.Length - 1))])
if ($info.Length -lt 65536 -or $prefix.TrimStart().StartsWith("<!doctype", [StringComparison]::OrdinalIgnoreCase) -or $prefix.TrimStart().StartsWith("<html", [StringComparison]::OrdinalIgnoreCase)) {
    Remove-Item $outFile -Force
    throw "下载内容不是有效的 rtw89 固件二进制（大小=$($info.Length) 字节，头部=$prefix）"
}

$hash = (Get-FileHash $outFile -Algorithm SHA256).Hash.ToLower()
Write-Host "下载并校验通过: $outFile ($($info.Length) 字节)"
Write-Host "SHA-256: $hash"
