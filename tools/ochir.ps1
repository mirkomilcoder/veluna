# Removes Veluna for this user. Settings stay in %APPDATA%\Veluna.
$to = "$env:LOCALAPPDATA\Programs\Veluna"
if (Test-Path "$to\veluna.exe") {
  Start-Process "$to\veluna.exe" '--autostart', 'off' -Wait
  Start-Process "$to\veluna.exe" '--restore' -Wait
  # Claude Code and Codex must not go on calling a program that is gone.
  Start-Process "$to\veluna.exe" '--remove-claude-hooks' -Wait
  $limit = (Get-Date).AddSeconds(15); while ((Get-Process veluna -EA SilentlyContinue) -and (Get-Date) -lt $limit) { Start-Sleep -Milliseconds 250 }
}
Remove-Item "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Veluna.lnk" -EA SilentlyContinue
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Veluna' -Recurse -EA SilentlyContinue
Set-Location $env:TEMP; Remove-Item $to -Recurse -Force -EA SilentlyContinue
