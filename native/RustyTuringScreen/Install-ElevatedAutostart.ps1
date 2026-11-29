#requires -RunAsAdministrator
# One-time setup: starts RustyTuringScreen silently at logon with the highest
# privileges, so LibreHardwareMonitor can read CPU temperature without a UAC
# prompt on every start. The account is detected from the current session.

$exe = Join-Path $PSScriptRoot 'bin\Debug\net8.0-windows10.0.26100.0\win-x64\RustyTuringScreen.exe'
if (-not (Test-Path $exe)) {
    $exe = Join-Path $PSScriptRoot 'bin\Release\net8.0-windows10.0.26100.0\win-x64\RustyTuringScreen.exe'
}
if (-not (Test-Path $exe)) {
    throw "RustyTuringScreen.exe not found. Build the app first."
}

$user = "$env:USERDOMAIN\$env:USERNAME"
$tr = '"' + $exe + '" --tray'

& schtasks.exe /Create /TN 'RustyTuringScreen' /TR $tr /SC ONLOGON /RU $user /RL HIGHEST /F
if ($LASTEXITCODE -ne 0) { throw "Cannot create the scheduled task." }

# The scheduled task replaces the ordinary Run-key entry.
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' `
    -Name 'RustyTuringScreen' -ErrorAction SilentlyContinue

Write-Host "Autostart installed for $user"
Write-Host "Remove with: schtasks /Delete /TN RustyTuringScreen /F"
