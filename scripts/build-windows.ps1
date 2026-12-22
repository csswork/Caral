# 在 Windows 上编译并打包 Caral（WinUI 3 界面）。
#
# 推荐流程：在 macOS 上先运行 scripts/build-windows.sh（交叉编译 caral_ffi.dll、生成 C# 绑定、下载内核与 geo 数据），
# 再在 Windows（或共享了这个仓库目录的虚拟机）里运行本脚本：
#
#   powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1            # 本机架构，输出 build\windows\publish\<rid>\
#   powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Arch x64  # 指定架构（x64 | arm64）
#   powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Run       # 编译后直接启动
#   powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -SelfContainedRuntime  # 绿色版：自带 Windows App Runtime
#
# 默认产物是 Native AOT 编译的原生 exe，使用系统共享的 Windows App Runtime（不随包携带，约小 70MB）；
# 用户电脑上没有时，Caral 启动会提示下载微软官方安装包。-SelfContainedRuntime 则把运行时一起打包，解压即用。
#
# 需要：.NET 10 SDK（winget install Microsoft.DotNet.SDK.10）；内核与 geo 数据缺失时用 Git Bash 运行下载脚本。
# 不在 Mac 上准备原生文件时，可加 -BuildRust 在 Windows 上直接编译 Rust 核心
# （另需 Rust 与 Visual Studio 生成工具的「使用 C++ 的桌面开发」，以及 cargo install uniffi-bindgen-cs）。
# GitHub Actions（.github/workflows/windows.yml）就是用 -BuildRust 在 Windows 运行器上完整构建的。
# 本文件以带 BOM 的 UTF-8 保存，Windows PowerShell 5.1 才能正确读取中文。
param(
    [ValidateSet("x64", "arm64", "")]
    [string]$Arch = "",
    [switch]$BuildRust,
    [switch]$SelfContainedRuntime,
    [switch]$Run
)
$ErrorActionPreference = "Stop"

$Root = Resolve-Path (Join-Path $PSScriptRoot "..")
$Win = Join-Path $Root "apps\windows"
$Out = Join-Path $Root "build\windows"

if ($Arch -eq "") {
    $Arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
}
$Rid = "win-$Arch"
$Platform = if ($Arch -eq "arm64") { "ARM64" } else { "x64" }
$Native = Join-Path $Out $Rid

if ($BuildRust) {
    Write-Host "==> 编译 Rust 核心与 C# 绑定"
    $Target = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
    Push-Location $Root
    cargo build --release -p caral-ffi --lib --target $Target
    if ($LASTEXITCODE -ne 0) { throw "Rust 编译失败" }
    New-Item -ItemType Directory -Force -Path $Native, (Join-Path $Win "Caral.Core\Ffi"), (Join-Path $Root "build\uniffi-cs") | Out-Null
    Copy-Item "target\$Target\release\caral_ffi.dll" $Native -Force
    uniffi-bindgen-cs --library "target\$Target\release\caral_ffi.dll" -c crates\caral-ffi\uniffi.toml --no-format -o build\uniffi-cs
    if ($LASTEXITCODE -ne 0) { throw "生成 C# 绑定失败" }
    $gen = Get-Content -Raw "build\uniffi-cs\caral_ffi.cs"
    Set-Content -Path (Join-Path $Win "Caral.Core\Ffi\CaralFfi.cs") -Value ("#pragma warning disable`r`n" + $gen) -Encoding utf8
    Pop-Location
}

New-Item -ItemType Directory -Force -Path $Native | Out-Null

# 内核与 geo 数据：没有时用仓库里的下载脚本（固定版本 + SHA-256 校验）获取，需要 Git Bash
if (-not ((Test-Path (Join-Path $Native "mihomo.exe")) -and (Test-Path (Join-Path $Native "geosite.dat")) -and (Test-Path (Join-Path $Native "Country.mmdb")))) {
    Write-Host "==> 下载并校验 mihomo 内核与 geo 数据"
    # 优先用 Git 自带的 bash：System32 里的 bash.exe 是 WSL 启动器，不能直接运行这些脚本
    $bashPath = Join-Path $env:ProgramFiles "Git\bin\bash.exe"
    if (-not (Test-Path $bashPath)) {
        $bash = Get-Command bash -All -ErrorAction SilentlyContinue | Where-Object { $_.Source -notlike "*\System32\*" } | Select-Object -First 1
        if ($bash) { $bashPath = $bash.Source }
    }
    if (-not (Test-Path $bashPath)) { throw "需要 Git Bash 来运行下载脚本（winget install Git.Git），或在 macOS 上运行 scripts/build-windows.sh" }
    Push-Location $Root
    & $bashPath scripts/fetch-mihomo.sh --windows
    if ($LASTEXITCODE -ne 0) { throw "下载 mihomo 失败" }
    & $bashPath scripts/fetch-geo.sh
    if ($LASTEXITCODE -ne 0) { throw "下载 geo 数据失败" }
    Pop-Location
    Copy-Item (Join-Path $Root "vendor\mihomo\windows-$Arch\mihomo.exe") $Native -Force
    Copy-Item (Join-Path $Root "vendor\geo\geosite.dat") (Join-Path $Native "geosite.dat") -Force
    Copy-Item (Join-Path $Root "vendor\geo\country.mmdb") (Join-Path $Native "Country.mmdb") -Force
}

# 语言包与 macOS 版共用同一份
$I18n = Join-Path $Out "i18n"
New-Item -ItemType Directory -Force -Path $I18n | Out-Null
Copy-Item (Join-Path $Root "apps\macos\Sources\Caral\i18n\*.json") $I18n -Force

foreach ($f in @("caral_ffi.dll", "mihomo.exe", "geosite.dat", "Country.mmdb")) {
    if (-not (Test-Path (Join-Path $Native $f))) {
        throw "缺少 $Native\$f。请先在 macOS 上运行 scripts/build-windows.sh，或加 -BuildRust 在本机编译 Rust 核心。"
    }
}
if (-not (Test-Path (Join-Path $Win "Caral.Core\Ffi\CaralFfi.cs"))) {
    throw "缺少 C# 绑定 apps\windows\Caral.Core\Ffi\CaralFfi.cs：请先运行 scripts/build-windows.sh，或加 -BuildRust"
}

Write-Host "==> 单元测试（逻辑层 + C# 绑定，加载本机的 caral_ffi.dll）"
New-Item -ItemType Directory -Force -Path (Join-Path $Root "target\release") | Out-Null
Copy-Item (Join-Path $Native "caral_ffi.dll") (Join-Path $Root "target\release\caral_ffi.dll") -Force
# 测试不传资源目录，核心只会去编译时的开发目录找内核；从 macOS 交叉编译的 DLL 记的是 Mac 上的路径，这里直接指定
$env:CARAL_MIHOMO = Join-Path $Native "mihomo.exe"
# 在 apps\windows 下运行：那里的 global.json 指定了 SDK 版本与测试运行器
Push-Location $Win
try {
    dotnet test --project Caral.Core.Tests -c Release -a $Arch
    if ($LASTEXITCODE -ne 0) { throw "单元测试失败" }

    Write-Host "==> 编译并发布 WinUI 界面（$Rid）"
    $Publish = Join-Path $Out "publish\$Rid"
    # 清掉旧产物：以前自带 .NET / Windows App SDK 运行时的几百个文件不能残留在发布目录里
    if (Test-Path $Publish) { Remove-Item -Recurse -Force $Publish }
    $SharedRuntime = if ($SelfContainedRuntime) { "false" } else { "true" }
    dotnet publish Caral\Caral.csproj -c Release -r $Rid -p:Platform=$Platform -p:CaralSharedRuntime=$SharedRuntime -o $Publish
    if ($LASTEXITCODE -ne 0) { throw "界面编译失败" }
    foreach ($f in @("LICENSE.txt", "GPL-3.0.txt", "THIRD-PARTY-NOTICES.txt")) {
        if (-not (Test-Path (Join-Path $Publish "licenses\$f"))) { throw "发布目录缺少许可证文件 licenses\$f" }
    }
    # 调试符号不随包发布（Native AOT 的 pdb 有几十 MB）
    Get-ChildItem $Publish -Recurse -Include *.pdb | Remove-Item -Force
}
finally {
    Pop-Location
}

$files = Get-ChildItem $Publish -Recurse -File
$mb = [math]::Round(($files | Measure-Object Length -Sum).Sum / 1MB, 1)
Write-Host ""
Write-Host "完成：$Publish\Caral.exe（$($files.Count) 个文件，共 $mb MB）"
Write-Host "调试时可用独立数据目录：`$env:CARAL_DATA_DIR = `"$env:TEMP\caral-dev`"; & `"$Publish\Caral.exe`""

if ($Run) {
    Start-Process (Join-Path $Publish "Caral.exe")
}
