<#
    Installe, contrôle, met à jour et désinstalle les vrais paquets de dist.
    -Machine  machine de GitHub : ouvre aussi l'app depuis le menu, et essaie le MSIX. L'installateur est essayé
              par un compte ordinaire, le MSIX par le compte administrateur qui l'ajoute (voir session-ordinaire.ps1).
    -Etape    réservé au script lui-même.
#>
param([ValidateSet('x64', 'arm64')][string]$Arch = 'x64', [switch]$Machine, [ValidateSet('', 'exe', 'msix')][string]$Etape = '')
$ErrorActionPreference = 'Stop'
if ($Machine -and !$Etape) {
    try { [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false } catch { }
    function Etape($nom) {
        $qui = @(if ($nom -eq 'msix') { '-Administrateur' })
        powershell -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\session-ordinaire.ps1" @qui $PSCommandPath -Arch $Arch -Machine -Etape $nom
        if ($LASTEXITCODE -ne 0) { throw "Essais $nom : échec ($LASTEXITCODE)" }
    }
    $echecs = @()
    try { Etape 'exe' } catch { $echecs += "$_" }
    try { Add-AppxPackage "$PSScriptRoot\..\..\dist\RARAR-Windows-$Arch.msix" -AllowUnsigned; Etape 'msix' }
    catch { $echecs += "$_" }
    finally { Get-AppxPackage RodrigueAdel.RARAR | Remove-AppxPackage }
    if ($echecs) { throw ($echecs -join ' ; ') }
    return
}
$depot = Split-Path (Split-Path $PSScriptRoot); $dist = "$depot\dist"
$classe = '{7E0B8C52-3D7A-4B7E-9C1F-52A4E1D0A7A2}'
$fiche = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{B5F0C6E2-6E0B-4F0B-9B7E-5D2F7C0A4E11}_is1'
if (Test-Path $fiche) { throw 'RARAR est déjà installée ici : cet essai la désinstallerait.' }
$version = [regex]::Match((Get-Content "$depot\engine\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
$travail = Join-Path $env:TEMP "rarar-paquets-$PID"
New-Item -ItemType Directory -Force "$travail\dossier" | Out-Null
$total = 0
function Verifier($quoi, [scriptblock]$test) { & $test; $script:total++; "  ok  $quoi" }
function Exiger($vrai, $sinon) { if (!$vrai) { throw $sinon } }
# Ce qu'il faut pour comprendre à distance un menu absent.
function Constat($menu) {
    $dll = (Get-ItemProperty "HKCU:\Software\Classes\CLSID\$classe\InprocServer32" -ErrorAction Ignore).'(default)'
    $charge = try { $o = [Activator]::CreateInstance([Type]::GetTypeFromCLSID([guid]$classe)); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($o); 'oui' } catch { "non, $($_.Exception.GetBaseException().Message)" }
    $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')
    "`n  Menu lu : $($menu -join ' | ')`n  DLL inscrite : $dll (présente : $($dll -and (Test-Path $dll)))`n  DLL chargée : $charge`n  Administrateur : $admin, processus $env:PROCESSOR_ARCHITECTURE, compte $env:USERNAME"
}
function Executer($exe, $arguments) {
    $p = Start-Process $exe -ArgumentList $arguments -PassThru
    if (!$p.WaitForExit(180000)) { $p.Kill(); throw "$exe ne finit pas" }
    Exiger ($p.ExitCode -eq 0) "$exe : code $($p.ExitCode)"
}
# Lit le menu contextuel comme l'Explorateur : IContextMenu, puis chaque sous-menu.
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class MenuContextuel {
    [ComImport, Guid("000214e6-0000-0000-c000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IShellFolder {
        void A(); void B(); void C(); void D(); void E(); void F(); void G();
        [PreserveSig] int GetUIObjectOf(IntPtr w, uint n, [MarshalAs(UnmanagedType.LPArray)] IntPtr[] items, ref Guid iid, IntPtr r, [MarshalAs(UnmanagedType.IUnknown)] out object o);
    }
    [ComImport, Guid("000214f4-0000-0000-c000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IContextMenu2 {
        [PreserveSig] int QueryContextMenu(IntPtr m, uint i, uint first, uint last, uint flags);
        [PreserveSig] int Invoke(ref Appel a); void GetCommandString(IntPtr c, uint t, IntPtr r, IntPtr n, uint max);
        [PreserveSig] int HandleMenuMsg(uint msg, IntPtr w, IntPtr l);
    }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)] static extern void SHParseDisplayName(string n, IntPtr b, out IntPtr pidl, uint a, out uint o);
    [DllImport("shell32.dll", PreserveSig = false)] static extern void SHBindToParent(IntPtr pidl, ref Guid iid, [MarshalAs(UnmanagedType.IUnknown)] out object o, out IntPtr last);
    [DllImport("user32.dll")] static extern IntPtr CreatePopupMenu();
    [DllImport("user32.dll")] static extern bool DestroyMenu(IntPtr m);
    [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
    [DllImport("user32.dll")] static extern IntPtr GetSubMenu(IntPtr m, int i);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuString(IntPtr m, uint i, StringBuilder s, int max, uint f);
    [DllImport("user32.dll")] static extern uint GetMenuItemID(IntPtr m, int i);
    [StructLayout(LayoutKind.Sequential)] struct Appel { public int taille; public uint masque; public IntPtr fenetre, verbe, parametres, dossier; public int montrer; public uint touche; public IntPtr icone; }
    static uint choisi;
    static void Lire(IContextMenu2 c, IntPtr m, string prefixe, List<string> noms, string clic) {
        for (int i = 0; i < GetMenuItemCount(m); i++) {
            var s = new StringBuilder(260); GetMenuString(m, (uint)i, s, 260, 0x400);
            if (s.Length == 0) continue;
            string nom = prefixe + s.ToString().Split('\t')[0].Replace("&", ""); noms.Add(nom);
            if (nom == clic) choisi = GetMenuItemID(m, i);
            IntPtr sous = GetSubMenu(m, i);
            if (sous != IntPtr.Zero && nom == "RARAR") { c.HandleMenuMsg(0x117, sous, (IntPtr)i); Lire(c, sous, nom + " > ", noms, clic); }
        }
    }
    /* Rend les entrées du menu ; avec `clic`, choisit aussi celle-ci. */
    public static string[] De(string chemin, string clic) {
        choisi = 0;
        IntPtr pidl, dernier; uint o; object dossier, menu; Guid f = typeof(IShellFolder).GUID, g = new Guid("000214e4-0000-0000-c000-000000000046");
        SHParseDisplayName(chemin, IntPtr.Zero, out pidl, 0, out o); SHBindToParent(pidl, ref f, out dossier, out dernier);
        Marshal.ThrowExceptionForHR(((IShellFolder)dossier).GetUIObjectOf(IntPtr.Zero, 1, new[] { dernier }, ref g, IntPtr.Zero, out menu));
        IntPtr m = CreatePopupMenu(); var noms = new List<string>(); var c = (IContextMenu2)menu;
        try { Marshal.ThrowExceptionForHR(c.QueryContextMenu(m, 0, 1, 0x7fff, 0)); Lire(c, m, "", noms, clic);
              if (!string.IsNullOrEmpty(clic)) {
                  if (choisi == 0) throw new Exception("Absent du menu : " + clic);
                  var a = new Appel { verbe = (IntPtr)(choisi - 1), montrer = 1 }; a.taille = Marshal.SizeOf(a);
                  Marshal.ThrowExceptionForHR(c.Invoke(ref a));
              }  }
        finally { DestroyMenu(m); Marshal.FreeCoTaskMem(pidl); }
        return noms.ToArray();
    }
}
'@

try {
  if ($Etape -ne 'msix') {
    'texte' | Set-Content "$travail\note.txt"; Compress-Archive "$travail\note.txt" "$travail\essai.zip"
    $setup = "$dist\RARAR-Windows-$Arch-Setup.exe"; $silence = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$travail\setup.log`""
    Verifier 'empreintes SHA-256' {
        foreach ($f in Get-ChildItem $dist -Filter "RARAR-Windows-$Arch*.sha256") {
            $somme, $nom = (Get-Content $f.FullName).Split(' ', 2); Exiger ((Get-FileHash "$dist\$($nom.Trim())").Hash -eq $somme) "Empreinte fausse : $nom"
        }
    }
    Verifier 'installation sans administrateur' {
        Executer $setup $silence
        $script:lieu = (Get-ItemProperty $fiche).InstallLocation.TrimEnd('\')
        Exiger ((Get-ItemProperty $fiche).DisplayVersion -eq $version) 'Version inattendue'
        Exiger (Test-Path "$lieu\RARAR.exe") 'RARAR.exe absente'
        Exiger (Test-Path "$([Environment]::GetFolderPath('Programs'))\RARAR.lnk") 'Absente du menu Démarrer'
    }
    Verifier "menu de l'Explorateur sur une archive, un fichier et un dossier" {
        $archive = [MenuContextuel]::De("$travail\essai.zip", $null)
        foreach ($n in 'Ouvrir avec RARAR', 'Extraire ici', 'Vérifier', 'Compresser en « essai.7z »') { Exiger ($archive -contains "RARAR > $n") "Absent du menu : $n $(Constat $archive)" }
        foreach ($c in "$travail\note.txt", "$travail\dossier") {
            $menu = [MenuContextuel]::De($c, $null)
            Exiger ($menu -contains 'RARAR > Compresser avec des options…') "Menu absent pour $c $(Constat $menu)"
            Exiger ($menu -notcontains 'RARAR > Extraire ici') "Extraction proposée pour $c"
        }
    }
    if ($Machine) {
        Verifier 'un clic dans le menu crée vraiment une archive' {
            [void][MenuContextuel]::De("$travail\note.txt", 'RARAR > Compresser en « note.7z »')
            for ($i = 0; $i -lt 100 -and !(Test-Path "$travail\note.7z"); $i++) { Start-Sleep -Milliseconds 200 }
            Exiger (Test-Path "$travail\note.7z") 'Archive absente'
            $p = Get-Process RARAR; [void]$p.CloseMainWindow(); if (!$p.WaitForExit(10000)) { $p.Kill() }
        }
    }
    Verifier 'ouvrir avec' { Exiger ((Get-Item 'HKCU:\Software\Classes\.zip\OpenWithProgids').Property -contains 'RARAR.Archive') 'Association absente' }
    Verifier 'mise à jour alors que le menu est chargé' {
        # Ce script vient de charger rarar_shell.dll, comme l'Explorateur.
        Exiger ((Get-Process -Id $PID).Modules.FileName -contains "$lieu\rarar_shell.dll") "La DLL devrait être chargée ici"
        Executer $setup $silence
        Exiger ((Get-FileHash "$lieu\rarar_shell.dll").Hash -eq (Get-FileHash "$depot\windows\dist\$Arch\RARAR\rarar_shell.dll").Hash) 'DLL non remplacée'
    }
    Verifier 'désinstallation complète' {
        Executer "$lieu\unins000.exe" $silence[0..2]
        for ($i = 0; $i -lt 50 -and (Test-Path $lieu); $i++) { Start-Sleep -Milliseconds 200 }
        Exiger (!(Test-Path $lieu)) "Restes dans $lieu : $((Get-ChildItem $lieu -Recurse -ErrorAction Ignore).Name -join ', ')"
        foreach ($cle in $fiche, "HKCU:\Software\Classes\CLSID\$classe", 'HKCU:\Software\Classes\Directory\shell\RARAR', 'HKCU:\Software\RARAR', 'HKCU:\Software\Classes\RARAR.Archive') { Exiger (!(Test-Path $cle)) "Clé oubliée : $cle" }
        Exiger (!(Test-Path -LiteralPath 'HKCU:\Software\Classes\*\shell\RARAR')) 'Menu oublié'
    }
    Verifier 'version portable lisible par Windows' {
        & "$env:SystemRoot\System32\tar.exe" -xf "$dist\RARAR-Windows-$Arch-Portable.zip" -C $travail; Exiger ($LASTEXITCODE -eq 0) 'Extraction refusée'
        Exiger ((Test-Path "$travail\RARAR\RARAR.exe") -and (Test-Path "$travail\RARAR\RARAR.portable")) 'Contenu inattendu'
    }
  }
    if ($Etape -eq 'msix') {
        Verifier 'MSIX : installation, lancement et menu' {
            $paquet = Get-AppxPackage RodrigueAdel.RARAR; Exiger $paquet 'Paquet absent'
            Start-Process "shell:AppsFolder\$($paquet.PackageFamilyName)!RARAR"
            for ($i = 0; $i -lt 100 -and !($p = Get-Process RARAR -ErrorAction Ignore | Where-Object MainWindowHandle -ne 0); $i++) { Start-Sleep -Milliseconds 200 }
            Exiger $p 'Aucune fenêtre'; Start-Sleep 2; $p.Refresh(); Exiger (!$p.HasExited) "L'app s'est arrêtée"
            Exiger ($p.Path -like "$($paquet.InstallLocation)*") 'Ce n''est pas la version du paquet'
            $menu = [Activator]::CreateInstance([Type]::GetTypeFromCLSID([guid]$classe)); Exiger $menu 'Menu introuvable'
            [void][Runtime.InteropServices.Marshal]::ReleaseComObject($menu)
            [void]$p.CloseMainWindow(); [void]$p.WaitForExit(10000)
        }
    }
    "$total essais des paquets réussis."
}
catch { if (Test-Path "$travail\setup.log") { Get-Content "$travail\setup.log" -Tail 25 }; throw }
finally {
    if ($Machine) { Get-Process RARAR -ErrorAction Ignore | Where-Object SessionId -eq (Get-Process -Id $PID).SessionId | Stop-Process }
    if ((Test-Path $fiche) -and $lieu) { Start-Process "$lieu\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait }
    Remove-Item $travail -Recurse -Force -ErrorAction Ignore
}
