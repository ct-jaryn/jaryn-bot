﻿$ErrorActionPreference = 'Stop'
Write-Host '[bz-vhid] 检查 Windows WDK 与编译器环境...'
$root = Split-Path -Parent $PSScriptRoot
$outDir = Join-Path $root 'build'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$cl = Get-Command cl.exe -ErrorAction SilentlyContinue
if (-not $cl) {
    Write-Warning '未在 PATH 中找到 cl.exe，请在 "x64 Native Tools Command Prompt for VS 2022" 中运行本脚本，并确保已安装 Windows Driver Kit (WDK)。'
    exit 1
}

$wdkRoot = $env:WDKContentRoot
if (-not $wdkRoot) { $wdkRoot = 'C:\Program Files (x86)\Windows Kits\10' }
if (-not (Test-Path $wdkRoot)) {
    throw "未找到 Windows Kits 目录：$wdkRoot，请先安装对应版本 WDK。"
}

Write-Host "[bz-vhid] WDK 目录：$wdkRoot"
Write-Host "[bz-vhid] 源码位置：$root\src\driver.c + hid_descriptor.h"
Copy-Item (Join-Path $root 'bz-vhid.inf') (Join-Path $outDir 'bz-vhid.inf') -Force
Write-Host "[bz-vhid] 请使用 WDK MSBuild/UMDF2 模板项目链接 vhfum.lib 编译输出 bz-vhid.dll 至 $outDir 后运行 install-vhid-dev.ps1。"
