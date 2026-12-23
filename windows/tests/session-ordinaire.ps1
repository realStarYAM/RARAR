<#
    Machines jetables de GitHub seulement : lance un essai dans la session Windows d'un vrai compte ordinaire.
      .\session-ordinaire.ps1 essai.ps1 [paramètres de l'essai]
      .\session-ordinaire.ps1 -Administrateur essai.ps1 [...]   avec le compte de la machine
    GitHub exécute tout en administrateur. Or Windows y ignore les menus installés pour un seul utilisateur, et
    WinUI n'y accepte pas le glisser-déposer. Un jeton restreint ne suffit pas : il faut un compte, sa session et
    son Explorateur, comme sur un vrai PC. La session s'ouvre par le Bureau à distance, de la machine vers elle-même.
    L'essai passe par une tâche planifiée : il tourne ainsi dans l'architecture du PC, même depuis un terminal émulé.
#>
$ErrorActionPreference = 'Stop'
if (!$env:GITHUB_ACTIONS) { throw 'Ce script crée un compte et ouvre le Bureau à distance : il ne sert que sur les machines de GitHub. Ici, lancer l''essai directement.' }
$suite = @($args); $admin = $suite[0] -eq '-Administrateur'
if ($admin) { $suite = @($suite | Select-Object -Skip 1) }
$script = (Resolve-Path $suite[0]).Path; $suite = @($suite | Select-Object -Skip 1)
$depot = Split-Path (Split-Path $PSScriptRoot); $compte = 'essai'; $echange = 'C:\rarar-session'

function Explorateur { Get-Process explorer -IncludeUserName -ErrorAction Ignore | Where-Object UserName -like "*\$compte" }
function Ouvrir-Session {
    # Au hasard, jamais affiché : il ne sert qu'à ouvrir cette session.
    $clair = 'Aa1!' + [guid]::NewGuid().ToString('N'); $secret = ConvertTo-SecureString $clair -AsPlainText -Force
    if (Get-LocalUser $compte -ErrorAction Ignore) { Set-LocalUser $compte -Password $secret }
    else { New-LocalUser $compte -Password $secret | Out-Null; Add-LocalGroupMember -SID S-1-5-32-545 -Member $compte -ErrorAction Ignore; Add-LocalGroupMember -SID S-1-5-32-555 -Member $compte }
    function Regler($cle, $nom, $valeur) { if (!(Test-Path $cle)) { New-Item $cle -Force | Out-Null }; Set-ItemProperty $cle $nom $valeur -Type DWord }
    # Ni questions de premier démarrage, qui passent devant tout, ni animation d'accueil.
    Regler 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE' 'DisablePrivacyExperience' 1
    Regler 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System' 'EnableFirstLogonAnimation' 0
    Regler 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server' 'fDenyTSConnections' 0
    Regler 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services' 'fPromptForPassword' 0
    Regler 'HKCU:\Software\Microsoft\Terminal Server Client' 'AuthenticationLevelOverride' 0
    # Continuer à dessiner la session même si sa fenêtre est cachée.
    foreach ($r in 'HKCU:', 'HKLM:') { Regler "$r\Software\Microsoft\Terminal Server Client" 'RemoteDesktop_SuppressWhenMinimized' 2 }
    Start-Service TermService
    & "$env:SystemRoot\System32\cmdkey.exe" /generic:TERMSRV/127.0.0.2 "/user:$env:COMPUTERNAME\$compte" "/pass:$clair" | Out-Null
    # Windows 11 n'admet qu'une session active à la fois : celle de la machine passe en arrière-plan.
    if ((Get-CimInstance Win32_OperatingSystem).ProductType -eq 1) { & "$env:SystemRoot\System32\tsdiscon.exe" (Get-Process -Id $PID).SessionId; Start-Sleep 2 }
    Start-Process "$env:SystemRoot\System32\mstsc.exe" '/v:127.0.0.2 /w:1600 /h:1000'
    for ($i = 0; $i -lt 240 -and !(Explorateur); $i++) { Start-Sleep 1 }
    & "$env:SystemRoot\System32\cmdkey.exe" /delete:TERMSRV/127.0.0.2 | Out-Null
    if (!(Explorateur)) {
        $vues = Get-Process | Where-Object MainWindowTitle | ForEach-Object { "$($_.Name) « $($_.MainWindowTitle) »" }
        $journal = 'LocalSessionManager', 'RemoteConnectionManager' | ForEach-Object { Get-WinEvent "Microsoft-Windows-TerminalServices-$_/Operational" -MaxEvents 6 -ErrorAction Ignore } | ForEach-Object { "$($_.Id) $($_.Message -replace '\s+', ' ')" }
        throw "Session ordinaire introuvable`n  Fenêtres : $($vues -join ', ')`n  Sessions : $((quser 2>&1 | Out-String).Trim())`n  Journal : $($journal -join "`n    ")"
    }
    Start-Sleep 10   # Laisse finir le premier démarrage du bureau.
}

New-Item -ItemType Directory -Force $echange | Out-Null
if ($admin) { $qui = "$env:COMPUTERNAME\$env:USERNAME" }
else {
    $qui = "$env:COMPUTERNAME\$compte"
    if (!(Explorateur)) { Ouvrir-Session }
    foreach ($d in $echange, $depot) { & "$env:SystemRoot\System32\icacls.exe" $d /grant "${compte}:(OI)(CI)M" /Q | Out-Null; if ($LASTEXITCODE) { throw "Droits refusés sur $d" } }
}
$nom = "rarar-$([guid]::NewGuid().ToString('N'))"; $sortie = "$echange\$nom.log"; $fin = "$echange\$nom.code"
$ligne = @($suite | ForEach-Object { if ("$_" -match '^-[A-Za-z]+$') { "$_" } else { "'$("$_".Replace("'", "''"))'" } }) -join ' '
[IO.File]::WriteAllText("$echange\$nom.ps1", @"
`$code = 1
function Noter { process { [IO.File]::AppendAllText('$sortie', "`$_``n") } }
try { Set-Location '$((Get-Location -PSProvider FileSystem).ProviderPath)'; & '$script' $ligne *>&1 | Out-String -Stream -Width 220 | Noter; `$code = 0 }
catch { `$_ | Out-String -Stream -Width 220 | Noter }
[IO.File]::WriteAllText('$fin', "`$code")
"@, (New-Object Text.UTF8Encoding $true))
try { [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false } catch { }
"Compte $(($qui -split '\\')[1]) : $(Split-Path $script -Leaf) $ligne"
$action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -Argument "-NoProfile -STA -WindowStyle Hidden -ExecutionPolicy Bypass -File $echange\$nom.ps1"
$droits = New-ScheduledTaskPrincipal -UserId $qui -LogonType Interactive -RunLevel $(if ($admin) { 'Highest' } else { 'Limited' })
Register-ScheduledTask $nom -Action $action -Principal $droits -Settings (New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -Priority 4) -Force | Out-Null
$lu = 0
function Suivre { if (Test-Path $sortie) { $t = [IO.File]::ReadAllText($sortie); if ($t.Length -gt $script:lu) { [Console]::Out.Write($t.Substring($script:lu)); $script:lu = $t.Length } } }
try {
    Start-ScheduledTask $nom; $limite = (Get-Date).AddMinutes(15)
    while (!(Test-Path $fin) -and (Get-Date) -lt $limite) { Start-Sleep -Milliseconds 500; try { Suivre } catch [IO.IOException] { } }
    Start-Sleep -Milliseconds 300; Suivre
    if (!(Test-Path $fin)) { throw "L'essai ne finit pas (tâche : $((Get-ScheduledTaskInfo $nom).LastTaskResult))" }
    $code = [int][IO.File]::ReadAllText($fin)
}
finally { Stop-ScheduledTask $nom -ErrorAction Ignore; Unregister-ScheduledTask $nom -Confirm:$false }
exit $code
