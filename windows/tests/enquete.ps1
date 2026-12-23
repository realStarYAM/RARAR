# TEMPORAIRE : compare les façons de lancer un essai sur les machines de GitHub.
param([string]$Arch)
$ErrorActionPreference = 'Continue'
$ici = $PSScriptRoot; $depot = Split-Path (Split-Path $ici); $sortie = 'C:\enquete'; New-Item -ItemType Directory -Force $sortie | Out-Null
$app = "$sortie\RARAR"; Copy-Item "$depot\windows\dist\$Arch\portable\RARAR" $app -Recurse
$cible = @{ x64 = 'x86_64'; arm64 = 'aarch64' }[$Arch]; Copy-Item "$depot\engine\target\$cible-pc-windows-msvc\release\rarar.exe" $sortie; Copy-Item "$ici\*.ps1" $sortie
icacls $sortie /grant '*S-1-5-32-545:(OI)(CI)M' /T /Q | Out-Null
$psh = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$menu = "-NoProfile -ExecutionPolicy Bypass -File $sortie\enquete-menu.ps1 -App $app"
$vue = "-NoProfile -ExecutionPolicy Bypass -File $sortie\interface.ps1 -App $app -Outil $sortie\rarar.exe -Saisie -Seulement accueil|seconde|glisser|poser -Sortie $sortie\"
function Dire($titre, $corps) { $corps = ($corps | Out-String).Trim(); "=== $titre`n$corps"; $m = $corps.Replace('%', '%25').Replace("`r", '').Replace("`n", '%0A'); "::warning title=$titre::$($m.Substring(0, [Math]::Min(3800, $m.Length)))" }
function Lire($n) { Get-Content "$sortie\$n.txt", "$sortie\$n.err" -ErrorAction Ignore }

$lua = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
Dire 'machine' @("EnableLUA=$($lua.EnableLUA) FilterAdministratorToken=$($lua.FilterAdministratorToken) Consent=$($lua.ConsentPromptBehaviorAdmin)"
    (Get-CimInstance Win32_OperatingSystem).Caption; "processus $([Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture)"
    Get-Process explorer, RuntimeBroker, sihost -IncludeUserName -ErrorAction Ignore | ForEach-Object { "$($_.Name) $($_.UserName) session $($_.SessionId)" }
    Get-Process | Where-Object MainWindowHandle -ne 0 | ForEach-Object { "fenêtre $($_.ProcessName) : $($_.MainWindowTitle)" })

function Direct($n, $a) { $p = Start-Process $psh $a -PassThru -WindowStyle Hidden -RedirectStandardOutput "$sortie\$n.txt" -RedirectStandardError "$sortie\$n.err"; if (!$p.WaitForExit(120000)) { $p.Kill() } }
function Tache($n, $a) {
    [IO.File]::WriteAllText("$sortie\$n.cmd", "@$psh $($a.Replace('|', '^|')) > $sortie\$n.txt 2> $sortie\$n.err")
    $qui = New-ScheduledTaskPrincipal -UserId "$env:COMPUTERNAME\$env:USERNAME" -LogonType Interactive -RunLevel Limited
    Register-ScheduledTask $n -Action (New-ScheduledTaskAction -Execute "$sortie\$n.cmd") -Principal $qui -Force | Out-Null
    Start-ScheduledTask $n; Start-Sleep 2; for ($i = 0; $i -lt 120 -and (Get-ScheduledTask $n).State -eq 'Running'; $i++) { Start-Sleep 1 }
    Stop-ScheduledTask $n; Add-Content "$sortie\$n.txt" "tâche : $((Get-ScheduledTaskInfo $n).LastTaskResult)"
}
$secret = ConvertTo-SecureString ("Aa1!" + [guid]::NewGuid()) -AsPlainText -Force
New-LocalUser essai -Password $secret | Out-Null; Add-LocalGroupMember -SID 'S-1-5-32-545' -Member essai -ErrorAction Ignore
$compte = New-Object Management.Automation.PSCredential "$env:COMPUTERNAME\essai", $secret
function Compte($n, $a) {
    $p = Start-Process $psh $a -Credential $compte -LoadUserProfile -WorkingDirectory $sortie -PassThru -WindowStyle Hidden -RedirectStandardOutput "$sortie\$n.txt" -RedirectStandardError "$sortie\$n.err"
    if (!$p.WaitForExit(120000)) { $p.Kill() }
}
foreach ($mode in 'Direct', 'Tache', 'Compte') {
    foreach ($e in 'menu', 'vue') {
        $n = "$mode-$e"; $a = if ($e -eq 'menu') { $menu } else { $vue + $mode }
        try { & $mode $n $a } catch { Add-Content "$sortie\$n.err" "$_" }
        Get-Process RARAR -ErrorAction Ignore | Stop-Process -Force; Start-Sleep 1
        Dire $n (Lire $n)
    }
}
# Le MSIX, lancé et lu en administrateur.
try { Add-AppxPackage "$depot\dist\RARAR-Windows-$Arch.msix" -AllowUnsigned; Direct 'msix' "-NoProfile -ExecutionPolicy Bypass -File $ici\installeurs.ps1 -Arch $Arch -Etape msix"; Dire 'msix' (Lire 'msix') } catch { Dire 'msix' "$_" }
Get-Process RARAR -ErrorAction Ignore | Stop-Process -Force; Get-AppxPackage RodrigueAdel.RARAR | Remove-AppxPackage
Remove-LocalUser essai
exit 0
