# TEMPORAIRE : ce que voit un compte donné. Sert à enquete.ps1.
param([string]$App)
$ErrorActionPreference = 'Continue'
$c = '{7E0B8C52-3D7A-4B7E-9C1F-52A4E1D0A7A2}'; $base = 'HKCU:\Software\Classes'
"compte $env:USERNAME, processus $([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture), session $((Get-Process -Id $PID).SessionId)"
& "$env:SystemRoot\System32\whoami.exe" /groups | Select-String 'S-1-16-|S-1-5-32-544' | ForEach-Object { "  $($_.Line -replace '\s+', ' ')" }
$t = "$env:TEMP\enquete"; New-Item -ItemType Directory -Force $t | Out-Null; 'x' | Set-Content "$t\a.txt"; Compress-Archive "$t\a.txt" "$t\a.zip" -Force
$source = [IO.File]::ReadAllText("$PSScriptRoot\installeurs.ps1")
Add-Type ([regex]::Match($source, "(?s)Add-Type @'\r?\n(.*?)\r?\n'@").Groups[1].Value)
$p = Start-Process "$App\RARAR.exe" '--integrer' -PassThru; [void]$p.WaitForExit(20000); "  --integrer : $($p.ExitCode)"
# Un verbe ordinaire, sans COM, pour départager.
New-Item "$base\Directory\shell\ESSAI\command" -Force | Out-Null; Set-ItemProperty "$base\Directory\shell\ESSAI" '(default)' 'ESSAI'; Set-ItemProperty "$base\Directory\shell\ESSAI\command" '(default)' 'notepad.exe'
try { $o = [Activator]::CreateInstance([Type]::GetTypeFromCLSID([guid]$c)); "  COM : oui" } catch { "  COM : $($_.Exception.GetBaseException().Message)" }
foreach ($f in "$t\a.zip", "$t\a.txt", $t) { try { "  $(Split-Path $f -Leaf) : $([MenuContextuel]::De($f, $null) -join ' | ')" } catch { "  $f : $_" } }
"  HKCR voit la clé : $(Test-Path -LiteralPath 'Registry::HKEY_CLASSES_ROOT\*\shell\RARAR')"
Remove-Item "$base\Directory\shell\ESSAI" -Recurse
Start-Process "$App\RARAR.exe" '--retirer' -Wait
