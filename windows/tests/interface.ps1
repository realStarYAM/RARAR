<#
    Essaie la vraie app, fenêtre ouverte, par l'accessibilité de Windows (celle du Narrateur).
    -App      dossier contenant RARAR.exe. Copié à part : les réglages de l'utilisateur ne bougent pas.
    -Sortie   dossier des captures.
    -Seulement  limite les essais à ceux dont le nom correspond (mise au point).
    -Clavier  essaie aussi les raccourcis. La fenêtre passe alors au premier plan.
#>
param([Parameter(Mandatory)][string]$App, [Parameter(Mandatory)][string]$Outil, [string]$Sortie = "$env:TEMP\rarar-captures", [switch]$Clavier, [string]$Seulement = "*")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Fenetre {
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Cadre r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    public struct Cadre { public int G, H, D, B; }
}
'@
[void][Fenetre]::SetProcessDPIAware()
$auto = [Windows.Automation.AutomationElement]
$total = 0

$travail = Join-Path $env:TEMP "rarar-essai-$PID"
$app2 = "$travail\app"; $donnees = "$travail\données"
New-Item -ItemType Directory -Force $app2, $donnees, $Sortie | Out-Null
Copy-Item "$App\*" $app2 -Recurse
New-Item -ItemType File -Force "$app2\RARAR.portable" | Out-Null
$exe = "$app2\RARAR.exe"
$script:p = $null

function Regler($theme, $matiere = 'Mica', $niveau = 'fast') {
    New-Item -ItemType Directory -Force "$app2\Réglages" | Out-Null
    $json = @{ Theme = $theme; Material = $matiere; RevealWhenDone = $false; Recents = @("$donnees\Projet été.zip") } | ConvertTo-Json
    [IO.File]::WriteAllText("$app2\Réglages\reglages.json", $json)
}
function Racine { $script:p.Refresh(); $auto::FromHandle($script:p.MainWindowHandle) }
function Trouver($nom, $type) {
    $tous = (Racine).FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)
    foreach ($e in $tous) {
        try { if ($e.Current.Name -like $nom -and (!$type -or $e.Current.ControlType.ProgrammaticName -eq "ControlType.$type")) { return $e } } catch { }
    }
}
function Attendre($nom, $type, $secondes = 15) {
    $fin = (Get-Date).AddSeconds($secondes)
    while ((Get-Date) -lt $fin) {
        if ($script:p.HasExited) { throw "RARAR s'est arrêtée (code $($script:p.ExitCode)). $(Get-Content "$app2\Réglages\erreur.txt" -Raw -Encoding utf8 -ErrorAction Ignore)" }
        if ($e = Trouver $nom $type) { return $e }
        Start-Sleep -Milliseconds 150
    }
    Photo 'echec'
    throw "Introuvable dans la fenêtre : $nom"
}
function Absent($nom, $secondes = 10) {
    $fin = (Get-Date).AddSeconds($secondes)
    while (Trouver $nom) { if ((Get-Date) -gt $fin) { Photo 'echec'; throw "Toujours présent : $nom" }; Start-Sleep -Milliseconds 150 }
}
function Motif($e, $motif) { $e.GetCurrentPattern($motif::Pattern) }
function Cliquer($nom, $type = 'Button') { (Motif (Attendre $nom $type) ([Windows.Automation.InvokePattern])).Invoke() }
function Choisir($nom) { (Motif (Attendre $nom 'ListItem') ([Windows.Automation.SelectionItemPattern])).Select() }
function Ecrire($nom, $texte) { (Motif (Attendre $nom 'Edit') ([Windows.Automation.ValuePattern])).SetValue($texte) }
function Photo($nom) {
    Start-Sleep -Milliseconds 400   # Laisse finir les transitions.
    $script:p.Refresh(); $w = $script:p.MainWindowHandle; $r = New-Object Fenetre+Cadre
    if (![Fenetre]::GetWindowRect($w, [ref]$r)) { return }
    $image = New-Object Drawing.Bitmap ($r.D - $r.G), ($r.B - $r.H)
    $dessin = [Drawing.Graphics]::FromImage($image); $dc = $dessin.GetHdc()
    [void][Fenetre]::PrintWindow($w, $dc, 2); $dessin.ReleaseHdc($dc); $image.Save("$Sortie\$nom.png")
}
function Lancer($arguments) {
    $n = if ($arguments) { Start-Process $exe -ArgumentList $arguments -PassThru } else { Start-Process $exe -PassThru }
    if (!$script:p -or $script:p.HasExited) {
        $script:p = $n
        $fin = (Get-Date).AddSeconds(30)
        do { Start-Sleep -Milliseconds 100; $n.Refresh() } while (!$n.HasExited -and $n.MainWindowHandle -eq 0 -and (Get-Date) -lt $fin)
        [void](Attendre 'Réglages' $null 20)
    } elseif (!$n.WaitForExit(15000)) { throw 'La seconde instance aurait dû passer la main à la première.' }
}
function Fermer { if ($script:p -and !$script:p.HasExited) { [void]$script:p.CloseMainWindow(); if (!$script:p.WaitForExit(10000)) { throw 'RARAR ne se ferme pas.' } } }
function Verifier($quoi, [scriptblock]$test) {
    if ($quoi -notlike $Seulement) { return }
    $debut = Get-Date
    & $test
    $script:total++
    '  ok  {0} ({1:n1} s)' -f $quoi, ((Get-Date) - $debut).TotalSeconds
}
function Exiger($vrai, $sinon) { if (!$vrai) { Photo 'echec'; throw $sinon } }

try {
    $projet = "$donnees\Projet été"
    New-Item -ItemType Directory -Force "$projet\Notes", "$projet\Images" | Out-Null
    [IO.File]::WriteAllText("$projet\Notes\lisez-moi.txt", "Bonjour à tous`n`nVoici les notes du projet.`n")
    Copy-Item "$App\Assets\Logo.png" "$projet\Images\logo.png"
    Copy-Item "$App\Licences.txt" "$projet\Licences.txt"
    [IO.File]::WriteAllText("$projet\Budget.csv", "poste;euros`nimpression;120`n")
    & $Outil create "$donnees\Projet été.zip" $projet | Out-Null
    & $Outil create -p 'secret é1' "$donnees\Privé.7z" "$projet\Notes" | Out-Null
    # Des octets au hasard ne se compressent pas : le travail dure assez pour être mis en pause.
    $gros = "$donnees\gros.bin"; $flux = [IO.File]::Create($gros); $bloc = New-Object byte[] (16MB); $hasard = New-Object Random 7
    1..24 | ForEach-Object { $hasard.NextBytes($bloc); $flux.Write($bloc, 0, $bloc.Length) }; $flux.Close()

    Regler 'Light'; Lancer
    Verifier 'accueil' { [void](Attendre 'Ouvrir une archive' 'Button'); Start-Sleep 1; Photo 'accueil-clair' }
    Verifier 'ouverture par une seconde instance' { Lancer "--ouvrir `"$donnees\Projet été.zip`""; [void](Attendre 'Projet été, dossier*' 'ListItem') }
    Verifier 'recherche et aperçu du texte' {
        Ecrire 'Rechercher' 'LISEZ'; Choisir 'lisez-moi.txt*'
        [void](Attendre 'Bonjour à tous*' 'Text'); Photo 'archive-clair'
    }
    Verifier "aperçu d'une image" { Ecrire 'Rechercher' 'logo'; Choisir 'logo.png*'; Start-Sleep 1; Photo 'image-clair' }
    Verifier 'vérification' { Cliquer 'Vérifier'; [void](Attendre 'Projet été.zip est intacte'); Cliquer 'Fermer'; Absent '*est intacte' }
    Verifier 'extraction' {
        Cliquer 'Extraire' 'SplitButton'; [void](Attendre 'Projet été.zip est extraite')
        # Le dossier d'origine existe déjà : rien n'est écrasé.
        $lu = Get-ChildItem $donnees -Directory | Where-Object Name -like 'Projet été ?*' | Select-Object -First 1
        Exiger $lu 'Dossier extrait introuvable'
        $copie = Get-ChildItem $lu.FullName -Recurse -Filter 'lisez-moi.txt' | Select-Object -First 1
        Exiger ((Get-FileHash $copie.FullName).Hash -eq (Get-FileHash "$projet\Notes\lisez-moi.txt").Hash) 'Le fichier extrait diffère'
        Photo 'extraite-clair'; Cliquer 'Fermer'
    }
    if ($Clavier) {
        Verifier 'navigation au clavier' {
            Ecrire 'Rechercher' ''; Choisir 'Projet été, dossier*'
            [void][Fenetre]::SetForegroundWindow($script:p.MainWindowHandle); Start-Sleep -Milliseconds 400
            Exiger ([Fenetre]::GetForegroundWindow() -eq $script:p.MainWindowHandle) 'La fenêtre ne passe pas au premier plan'
            (Attendre 'Projet été, dossier*' 'ListItem').SetFocus()
            [Windows.Forms.SendKeys]::SendWait('{ENTER}'); [void](Attendre 'Budget.csv*' 'ListItem')
            [Windows.Forms.SendKeys]::SendWait('%{UP}'); [void](Attendre 'Projet été, dossier*' 'ListItem')
        }
    }
    Verifier 'mot de passe faux puis juste' {
        Lancer "--extraire `"$donnees\Privé.7z`""
        Ecrire 'Mot de passe' 'faux'; Cliquer 'Déverrouiller'; [void](Attendre 'Mot de passe incorrect'); Photo 'mot-de-passe-clair'
        Ecrire 'Mot de passe' 'secret é1'; Cliquer 'Déverrouiller'; [void](Attendre 'Privé.7z est extraite')
        Exiger (Get-ChildItem $donnees -Recurse -Filter 'lisez-moi.txt' | Where-Object FullName -notlike '*Projet*') "Rien n'a été extrait"
        Cliquer 'Fermer'
    }
    Verifier 'pause, reprise et résultat intact' {
        Lancer "--7z `"$gros`""
        Cliquer 'Mettre en pause'; [void](Attendre 'Reprendre' 'Button'); Start-Sleep -Milliseconds 600
        $avant = (Get-ChildItem $donnees -Force | Measure-Object Length -Sum).Sum; Start-Sleep 2
        $apres = (Get-ChildItem $donnees -Force | Measure-Object Length -Sum).Sum
        Exiger ($avant -eq $apres) "La pause n'arrête pas le travail"
        Photo 'pause-clair'; Cliquer 'Reprendre'; Start-Sleep -Milliseconds 300; Photo 'progression-clair'
        [void](Attendre 'gros.7z est prête' $null 120); Cliquer 'Fermer'
        & $Outil test "$donnees\gros.7z" | Out-Null; Exiger ($LASTEXITCODE -eq 0) 'Archive abîmée'
    }
    Verifier 'annulation sans reste' {
        $avant = @(Get-ChildItem $donnees -Force).Count
        Lancer "--7z `"$gros`""; Cliquer 'Annuler'; Absent 'Compression de *'
        Exiger (@(Get-ChildItem $donnees -Force).Count -eq $avant) 'Des fichiers incomplets restent'
    }
    Verifier 'création avec options' {
        Lancer "--compresser `"$projet`" `"$gros`""
        Ecrire 'Nom' 'Mon archive'; Start-Sleep -Milliseconds 500; Photo 'composer-clair'
        (Motif (Attendre 'Protéger par mot de passe*' 'Button') ([Windows.Automation.TogglePattern])).Toggle()
        Ecrire 'Mot de passe' 'abc'; Ecrire 'Confirmer le mot de passe' 'abd'; Start-Sleep -Milliseconds 300
        Exiger (!(Attendre 'Compresser' 'Button').Current.IsEnabled) 'Deux mots de passe différents acceptés'
        Ecrire 'Confirmer le mot de passe' 'abc'; Start-Sleep -Milliseconds 300; Cliquer 'Compresser'
        [void](Attendre 'Mon archive.* est prête' $null 120); Cliquer 'Fermer'
        $faite = Get-ChildItem $donnees -Filter 'Mon archive.*' | Select-Object -First 1
        & $Outil test -p 'abc' $faite.FullName | Out-Null; Exiger ($LASTEXITCODE -eq 0) 'Archive abîmée'
    }
    Verifier 'réglages et licences' {
        Cliquer 'Réglages'; [void](Attendre 'Deux amis, une compression.'); Photo 'reglages-clair'
        Cliquer 'Licences et crédits'; [void](Attendre '*UnRAR*' $null 10); Photo 'licences-clair'; Cliquer 'Fermer'; Start-Sleep -Milliseconds 500
    }
    Fermer
    foreach ($m in 'Mica', 'Acrylic') {
        Verifier "mode sombre, $m" {
            Regler 'Dark' $m; $s = $m.ToLower()
            Lancer; Start-Sleep 1; Photo "accueil-sombre-$s"
            Lancer "--ouvrir `"$donnees\Projet été.zip`""; Ecrire 'Rechercher' 'l'; Choisir 'logo.png*'; Start-Sleep 1; Photo "archive-sombre-$s"
            if ($m -eq 'Mica') {
                Lancer "--7z `"$gros`""; [void](Attendre 'Mettre en pause' 'Button'); Start-Sleep -Milliseconds 700; Photo 'progression-sombre'; Cliquer 'Annuler'; Absent 'Compression de *'
                Cliquer 'Réglages'; [void](Attendre 'Deux amis, une compression.'); Photo 'reglages-sombre'
            }
            Fermer
        }
    }
    "$total essais de l'interface réussis. Captures : $Sortie"
}
finally {
    if ($script:p -and !$script:p.HasExited) { $script:p.Kill(); $script:p.WaitForExit() }
    Start-Sleep -Milliseconds 300
    Remove-Item $travail -Recurse -Force -ErrorAction Ignore
}
