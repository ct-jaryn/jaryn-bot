#Requires -Version 5.1
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$Exe = Join-Path $Root "dist\bz-emp.exe"
if (-not (Test-Path $Exe)) {
    $Exe = Join-Path $Root "target\release\bz-emp.exe"
}
if (-not (Test-Path $Exe)) {
    throw "未找到 bz-emp.exe，请先运行 scripts\build-windows.ps1 构建。"
}

# 禁止在 Session 0 无头服务运行，提醒必须位于交互式 Windows 桌面
$SessionId = (Get-Process -Id $PID).SessionId
if ($SessionId -eq 0) {
    Write-Warning "当前位于 Session 0，Windows 桌面截屏与键鼠驱动将不可用！请在已登录的用户桌面会话中运行。"
}

$DataDir = if ($env:BZ_EMP_DATA) { $env:BZ_EMP_DATA } else { Join-Path $Root "data" }
$Addr = if ($env:BZ_EMP_ADDR) { $env:BZ_EMP_ADDR } else { "127.0.0.1:17920" }

Write-Host "正在执行百智办公与 Windows 桌面环境自检..." -ForegroundColor Cyan
& $Exe --data $DataDir doctor

Write-Host "启动百智超级 AI 员工控制台: http://$Addr" -ForegroundColor Green
Start-Process "http://$Addr"
& $Exe --data $DataDir serve --addr $Addr
