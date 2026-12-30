﻿$ErrorActionPreference = 'Stop'
Write-Host '[bz-vhid] 开发测试签名安装脚本（需管理员权限 + testsigning on）'
$root = Split-Path -Parent $PSScriptRoot
$buildDir = Join-Path $root 'build'
$infPath = Join-Path $buildDir 'bz-vhid.inf'
$dllPath = Join-Path $buildDir 'bz-vhid.dll'

if (-not (Test-Path $dllPath)) {
    throw "缺少编译产物：$dllPath。请先运行 .\scripts\build-vhid.ps1 完成 WDK 编译。"
}

$certName = 'CN=BzVirtualHidDevTest'
$cert = Get-ChildItem Cert:\LocalMachine\My | Where-Object { $_.Subject -eq $certName } | Select-Object -First 1
if (-not $cert) {
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $certName -CertStoreLocation Cert:\LocalMachine\My
    Export-Certificate -Cert $cert -FilePath (Join-Path $buildDir 'bz-vhid-dev.cer') | Out-Null
    Import-Certificate -FilePath (Join-Path $buildDir 'bz-vhid-dev.cer') -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
    Import-Certificate -FilePath (Join-Path $buildDir 'bz-vhid-dev.cer') -CertStoreLocation Cert:\LocalMachine\TrustedPublisher | Out-Null
}

Write-Host '[bz-vhid] 安装驱动包并创建 Root\BzVirtualHid 虚拟设备...'
pnputil /add-driver $infPath /install
$devgen = Get-Command devgen.exe -ErrorAction SilentlyContinue
if ($devgen) {
    devgen /add /bus ROOT /hardwareid Root\BzVirtualHid
} else {
    Write-Warning '未找到 WDK devgen.exe，请用 devcon install bz-vhid.inf Root\BzVirtualHid 完成设备枚举。'
}
Write-Host '[bz-vhid] 安装完成，请运行 bz-emp.exe doctor 检查 active_backend 是否为 virtual-hid-vhf。'
