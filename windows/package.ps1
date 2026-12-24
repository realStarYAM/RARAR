<#
    Construit l'app Windows, puis dans dist : l'installateur EXE, la version portable et le MSIX,
    chacun avec son empreinte SHA-256.   .\windows\package.ps1 [-Arch x64|arm64]
    L'autre architecture que celle du PC demande la cible Rust et les outils C++ correspondants.
#>
param([ValidateSet('x64', 'arm64')][string]$Arch)
$ErrorActionPreference = 'Stop'
# L'architecture du PC, pas celle du programme appelant : sur un PC ARM64, un terminal x64 émulé
# (Git Bash, par exemple) transmet PROCESSOR_ARCHITECTURE=AMD64.
$hote = if ((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment').PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' }
if (!$Arch) { $Arch = $hote }
$cibles = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc' }
$ici = $PSScriptRoot; $depot = Split-Path $ici; $dist = "$depot\dist"; $travail = "$ici\dist\$Arch"
$version = [regex]::Match((Get-Content "$depot\engine\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
function Controler($quoi) { if ($LASTEXITCODE -ne 0) { throw "$quoi : échec ($LASTEXITCODE)" } }

"Construction de RARAR $version pour $Arch, sur un PC $hote (processus : $env:PROCESSOR_ARCHITECTURE)..."
if ($Arch -ne $hote) {
    $cargo = "$env:USERPROFILE\.cargo\bin"; if (Test-Path "$cargo\rustup.exe") { $env:Path = "$cargo;$env:Path" }
    if ((rustup target list --installed) -notcontains $cibles[$Arch]) { throw "Construire pour $Arch sur ce PC $hote demande : rustup target add $($cibles[$Arch])" }
    $outilsC = @{ x64 = 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'; arm64 = 'Microsoft.VisualStudio.Component.VC.Tools.ARM64' }[$Arch]
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (!(Test-Path $vswhere) -or !(& $vswhere -all -products * -requires $outilsC -property installationPath)) { throw "Construire pour $Arch sur ce PC $hote demande le composant Visual Studio $outilsC" }
    "Attention : ces paquets $Arch ne sont pas essayés sur ce PC $hote."
}
if (Test-Path $travail) { Remove-Item $travail -Recurse -Force }
New-Item -ItemType Directory -Force $dist, $travail | Out-Null
# L'édition de liens native cherche vswhere dans le PATH.
$env:Path += ";${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer"
dotnet publish "$ici\RARAR\RARAR.csproj" -c Release -r "win-$Arch" -o "$travail\RARAR" -nologo -v quiet
Controler 'Construction'

'Contrôles...'
$app = "$travail\RARAR"
$attendus = 'RARAR.exe', 'RARAR.pri', 'MainWindow.xbf', 'rarar_ffi.dll', 'rarar_shell.dll', 'Licences.txt', 'Assets\Logo.png'
foreach ($f in $attendus) { if (!(Test-Path "$app\$f")) { throw "Fichier absent de l'app : $f" } }
$machine = @{ x64 = 0x8664; arm64 = 0xAA64 }[$Arch]
foreach ($f in 'RARAR.exe', 'rarar_ffi.dll', 'rarar_shell.dll') {
    $o = [IO.File]::ReadAllBytes("$app\$f")
    if ([BitConverter]::ToUInt16($o, [BitConverter]::ToInt32($o, 60) + 4) -ne $machine) { throw "Architecture inattendue : $f" }
}
# Chemins personnels, en UTF-8 et en UTF-16.
$latin = [Text.Encoding]::GetEncoding(28591)
foreach ($f in Get-ChildItem $app -Recurse -File) {
    $texte = $latin.GetString([IO.File]::ReadAllBytes($f.FullName))
    foreach ($chemin in $env:USERPROFILE, $env:USERPROFILE.Replace('\', '/'), $depot) {
        foreach ($code in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) {
            if ($texte.IndexOf($latin.GetString($code.GetBytes($chemin)), [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "Un chemin personnel figure dans $($f.Name)" }
        }
    }
}

# Outils de construction, pris dans des paquets NuGet de version fixée : rien n'est installé.
$outils = "$ici\outils\outils.csproj"
dotnet restore $outils -nologo -v quiet; Controler 'Outils'
$paquets = if ($env:NUGET_PACKAGES) { $env:NUGET_PACKAGES } else { "$env:USERPROFILE\.nuget\packages" }
$lus = @{}; foreach ($r in ([xml](Get-Content $outils -Raw)).Project.ItemGroup.PackageReference) { $lus[$r.Include] = "$paquets\$($r.Include.ToLower())\$($r.Version)" }
$iscc = "$($lus['Tools.InnoSetup'])\tools\ISCC.exe"
$kit = (Get-ChildItem "$($lus['Microsoft.Windows.SDK.BuildTools'])\bin" -Directory | Select-Object -Last 1).FullName + "\$hote"

'Installateur EXE...'
& $iscc /Qp "/DVersion=$version" "/DArch=$Arch" "/DSource=$app" "/DSortie=$dist" "$ici\installateur.iss"; Controler 'Inno Setup'

'Version portable...'
$portable = "$travail\portable\RARAR"
Copy-Item $app $portable -Recurse -Force -Container:$true
# Ce fichier vide dit à RARAR de garder ses réglages dans son propre dossier.
New-Item -ItemType File "$portable\RARAR.portable" | Out-Null
$zip = "$dist\RARAR-Windows-$Arch-Portable.zip"
if (Test-Path $zip) { Remove-Item $zip }
# Compressée par RARAR elle-même, dans la version que ce PC sait lancer.
$outil = "$depot\engine\target\$($cibles[$hote])\release\rarar.exe"
if ($Arch -ne $hote) { & "$ici\moteur.ps1" -Cible $cibles[$hote]; Controler 'Outil de compression' }
& $outil create --level maximum $zip $portable | Out-Null; Controler 'Version portable'
& $outil test $zip | Out-Null; Controler 'Contrôle de la version portable'

'MSIX...'
$msix = "$travail\msix"
Copy-Item $app $msix -Recurse
Copy-Item "$ici\msix\Assets\*" "$msix\Assets"
$modele = [IO.File]::ReadAllText("$ici\msix\AppxManifest.xml")
[IO.File]::WriteAllText("$msix\AppxManifest.xml", $modele.Replace('@VERSION@', $version).Replace('@ARCH@', $Arch))
& "$kit\makepri.exe" createconfig /cf "$travail\pri.xml" /dq fr-FR /o | Out-Null; Controler 'makepri'
# Un seul fichier de ressources pour tout le paquet.
$config = [xml](Get-Content "$travail\pri.xml" -Raw)
$config.SelectNodes('//packaging') | ForEach-Object { [void]$_.ParentNode.RemoveChild($_) }
$config.Save("$travail\pri.xml")
# WinUI décrit déjà ses propres fichiers : on ne réunit que les .pri et les icônes du paquet.
$index = "$travail\index"
New-Item -ItemType Directory -Force "$index\Assets" | Out-Null
Copy-Item "$app\*.pri" $index; Copy-Item "$ici\msix\Assets\*" "$index\Assets"
& "$kit\makepri.exe" new /pr $index /cf "$travail\pri.xml" /mn "$msix\AppxManifest.xml" /of "$msix\resources.pri" /o | Out-Null; Controler 'makepri'
$paquet = "$dist\RARAR-Windows-$Arch.msix"
& "$kit\makeappx.exe" pack /d $msix /p $paquet /o | Out-Null; Controler 'makeappx'

$faits = "RARAR-Windows-$Arch-Setup.exe", "RARAR-Windows-$Arch-Portable.zip", "RARAR-Windows-$Arch.msix"
foreach ($f in $faits) {
    # Même forme que sha256sum, pour être relu par `sha256sum -c`.
    [IO.File]::WriteAllText("$dist\$f.sha256", "$((Get-FileHash "$dist\$f").Hash.ToLower())  $f`n")
    '{0,-36} {1,6:n1} Mo' -f $f, ((Get-Item "$dist\$f").Length / 1MB)
}
