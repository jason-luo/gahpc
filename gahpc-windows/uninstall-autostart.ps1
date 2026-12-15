$ErrorActionPreference = 'Stop'

$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
Remove-ItemProperty -LiteralPath $runKey -Name 'gahpc-windows' -ErrorAction SilentlyContinue

Write-Host '已取消 gahpc-windows 开机自启'
