#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
try {
    Write-Host "[1/5] 运行 Bot 2.0 防臃肿与架构 DAG 门禁..." -ForegroundColor Cyan
    if (Get-Command python -ErrorAction SilentlyContinue) {
        python scripts\check-arch.py
    } elseif (Get-Command py -ErrorAction SilentlyContinue) {
        py -3 scripts\check-arch.py
    } else {
        Write-Warning "未检测到 python，跳过本地 check-arch.py 静态扫描"
    }

    Write-Host "[2/5] 运行全 Workspace Rust 单元测试与集成测试（隔离仿真桌面）..." -ForegroundColor Cyan
    $prevMock = $env:BZ_EMP_MOCK_DESKTOP
    $env:BZ_EMP_MOCK_DESKTOP = "1"
    try {
        cargo test --workspace
    } finally {
        $env:BZ_EMP_MOCK_DESKTOP = $prevMock
    }

    Write-Host "[3/5] 运行全 Workspace Clippy 零警告门禁..." -ForegroundColor Cyan
    cargo clippy --workspace --all-targets -- -D warnings

    Write-Host "[4/5] 构建 Windows 正式发布单二进制 bz-emp.exe..." -ForegroundColor Cyan
    cargo build --release -p bot-app

    $OutDir = Join-Path $Root "dist"
    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    $ExeSrc = Join-Path $Root "target\release\bz-emp.exe"
    $ExeDst = Join-Path $OutDir "bz-emp.exe"
    Copy-Item -Force $ExeSrc $ExeDst

    Write-Host "[5/5] 生成百智办公专家包..." -ForegroundColor Cyan
    & $ExeDst pack-expert --out (Join-Path $OutDir "baizhi-employee-expert")
    $ZipPath = Join-Path $OutDir "baizhi-employee-expert.zip"
    if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
    Compress-Archive -Path (Join-Path $OutDir "baizhi-employee-expert\*") -DestinationPath $ZipPath

    Write-Host "Bot 2.0 构建完成：" -ForegroundColor Green
    Write-Host "  可执行文件: $ExeDst"
    Write-Host "  专家包 ZIP: $ZipPath"
} finally {
    Pop-Location
}
