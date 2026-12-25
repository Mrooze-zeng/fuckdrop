param(
    [string]$OutExe = (Join-Path $env:TEMP "fuckdrop-gui\fuckdrop-gui.exe")
)

$ErrorActionPreference = "Stop"
$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if (-not (Test-Path $csc)) {
    throw "未找到 .NET Framework csc.exe: $csc"
}

$outDir = Split-Path -Parent $OutExe
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$src = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) "FuckDropGui.cs"

& $csc /nologo /target:winexe /utf8output /optimize+ "/out:$OutExe" /r:System.Windows.Forms.dll /r:System.Drawing.dll $src
if ($LASTEXITCODE -ne 0) {
    throw "编译 fuckdrop-gui.exe 失败，退出码: $LASTEXITCODE"
}

$size = (Get-Item $OutExe).Length
Write-Host "编译成功: $OutExe ($size 字节)"
