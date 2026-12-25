# 仅执行本地离线编译并输出到 Temp 目录，绝不安装/加载驱动，绝不影响当前网络与 VPN。
param(
    [string]$OutDir = (Join-Path $env:TEMP "fuckdrop-wdk-out")
)

$ErrorActionPreference = "Stop"

$vsPath = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools"
$msvcVer = (Get-ChildItem (Join-Path $vsPath "VC\Tools\MSVC") | Sort-Object Name -Descending | Select-Object -First 1).Name
$msvcRoot = Join-Path $vsPath "VC\Tools\MSVC\$msvcVer"
$cl = Join-Path $msvcRoot "bin\Hostx64\x64\cl.exe"
$link = Join-Path $msvcRoot "bin\Hostx64\x64\link.exe"

$wdkRoot = "C:\Program Files (x86)\Windows Kits\10"
$sdkVer = "10.0.28000.0"
$umdfVer = "2.33"

$incArgs = @(
    "/I`"$msvcRoot\include`"",
    "/I`"$wdkRoot\Include\$sdkVer\ucrt`"",
    "/I`"$wdkRoot\Include\$sdkVer\um`"",
    "/I`"$wdkRoot\Include\$sdkVer\shared`"",
    "/I`"$wdkRoot\Include\wdf\umdf\$umdfVer`""
)

$libArgs = @(
    "/LIBPATH:`"$msvcRoot\lib\x64`"",
    "/LIBPATH:`"$wdkRoot\Lib\$sdkVer\ucrt\x64`"",
    "/LIBPATH:`"$wdkRoot\Lib\$sdkVer\um\x64`"",
    "/LIBPATH:`"$wdkRoot\Lib\wdf\umdf\x64\$umdfVer`""
)

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$src = Join-Path $scriptDir "fd_regproxy.c"
$obj = Join-Path $OutDir "fd_regproxy.obj"
$dll = Join-Path $OutDir "fd_regproxy.dll"

Write-Host "正在离线编译 UMDF $umdfVer 驱动 (不会安装到系统，不影响 VPN)..."
& $cl /nologo /c /W4 /utf-8 /D_AMD64_ /DAMD64 /DWIN32 /D_WIN32_WINNT=0x0A00 /DNTDDI_VERSION=0x0A00000B /DUMDF_VERSION_MAJOR=2 /DUMDF_VERSION_MINOR=33 /DFD_REGPROXY_HAVE_WDK @incArgs "/Fo$obj" $src
if ($LASTEXITCODE -ne 0) {
    throw "cl.exe 编译失败，退出码: $LASTEXITCODE"
}

& $link /nologo /DLL /OUT:$dll @libArgs $obj wdfdriverstubum.lib kernel32.lib ntdll.lib vcruntime.lib libcmt.lib /NOENTRY
if ($LASTEXITCODE -ne 0) {
    throw "link.exe 链接失败，退出码: $LASTEXITCODE"
}

Write-Host "编译成功: $dll"
