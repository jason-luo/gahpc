param(
    [string] $ExePath = (Join-Path $PSScriptRoot 'gahpc-windows.exe')
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $ExePath)) {
    throw "找不到可执行文件：$ExePath"
}

$resolved = (Resolve-Path -LiteralPath $ExePath).Path
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
if (-not (Test-Path -LiteralPath $runKey)) {
    New-Item -Path $runKey -Force | Out-Null
}

# --tray is a no-op marker; the shell always shows the tray icon.
$command = '"' + $resolved + '" --tray'
New-ItemProperty -LiteralPath $runKey -Name 'gahpc-windows' -Value $command -PropertyType String -Force | Out-Null

Write-Host "已设置开机自启：$command"
