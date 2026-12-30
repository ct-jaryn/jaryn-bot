﻿$ErrorActionPreference = 'Stop'
Write-Host '[bz-vhid] 卸载虚拟 HID 设备与驱动包...'
$devs = pnputil /enum-devices /instanceid "ROOT\*" | Select-String -Pattern 'BzVirtualHid' -Context 0,1
if ($devs) {
    Write-Host '[bz-vhid] 正在移除虚拟根设备...'
    $devgen = Get-Command devgen.exe -ErrorAction SilentlyContinue
    if ($devgen) {
        devgen /remove /hardwareid Root\BzVirtualHid
    }
}
$oemLine = pnputil /enum-drivers | Select-String -Pattern 'bz-vhid.inf' -Context 2,0
if ($oemLine) {
    $m = [regex]::Match($oemLine.Context.PreContext -join ' ', 'oem\d+\.inf')
    if ($m.Success) {
        pnputil /delete-driver $m.Value /uninstall /force
    }
}
Write-Host '[bz-vhid] 清理完成；bz-emp.exe 将自动回退至 Level 0 Win32SendInputBackend。'
