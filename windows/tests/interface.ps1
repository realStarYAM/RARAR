<#
    Essaie la vraie app, fenêtre ouverte, par l'accessibilité de Windows (celle du Narrateur).
    -App      dossier contenant RARAR.exe. Copié à part : les réglages de l'utilisateur ne bougent pas.
    -Sortie   dossier des captures.
    -Seulement  limite les essais à ceux dont le nom contient cette expression (mise au point).
    -Saisie   essaie aussi le clavier et le glisser-déposer : l'essai prend la souris quelques secondes.
#>
param([Parameter(Mandatory)][string]$App, [Parameter(Mandatory)][string]$Outil, [string]$Sortie = "$env:TEMP\rarar-captures", [switch]$Saisie, [string]$Seulement = ".")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Fenetre {
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr w, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Cadre r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr w, out int id);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr apres, int x, int y, int l, int h, uint o);
    /* Au-dessus des autres, sans y rester. */
    public static void Montrer(IntPtr w) { SetWindowPos(w, (IntPtr)(-1), 0, 0, 0, 0, 0x13); SetWindowPos(w, (IntPtr)(-2), 0, 0, 0, 0, 0x13); }
    public static void Placer(IntPtr w, int x, int y, int l, int h) { SetWindowPos(w, IntPtr.Zero, x, y, l, h, 0x14); }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr w, int a, out Cadre r, int taille);
    public struct Cadre { public int G, H, D, B; }
}
'@
[void][Fenetre]::SetProcessDPIAware()
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing @'
using System; using System.Drawing; using System.IO; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
/* Joue le rôle de l'Explorateur : un carré d'où l'on fait glisser un fichier, et où l'on en dépose. */
public class Quai : Form {
    public string Fichier; public volatile string Recu, Vu = "rien", Etat = "jamais commencé", Cible = "aucune"; public volatile bool Accepte, Atteint; public IntPtr Vise; public Point Milieu; IntPtr poignee;
    [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
    protected override void OnMouseDown(MouseEventArgs e) { Etat = "commencé"; Etat = "terminé : " + DoDragDrop(new DataObject(DataFormats.FileDrop, new[] { Fichier }), DragDropEffects.Copy); }
    /* La fenêtre survolée vient de dire si elle accepte : c'est ce que montre le curseur à l'utilisateur. */
    protected override void OnGiveFeedback(GiveFeedbackEventArgs e) { Accepte = e.Effect != DragDropEffects.None; base.OnGiveFeedback(e); }
    protected override void OnDragEnter(DragEventArgs e) { Vu = string.Join(", ", e.Data.GetFormats()) + " " + e.AllowedEffect; Accepte = e.Data.GetDataPresent(DataFormats.FileDrop); e.Effect = Accepte ? DragDropEffects.Copy : DragDropEffects.None; }
    protected override void OnDragDrop(DragEventArgs e) {
        var f = e.Data.GetData(DataFormats.FileDrop) as string[];
        Recu = f == null || f.Length == 0 ? "rien" : Path.GetFileName(f[0]) + "|" + (File.Exists(f[0]) ? File.ReadAllText(f[0]) : "absent");
    }
    public static Quai Ouvrir(string fichier) {
        Quai q = null; var pret = new ManualResetEvent(false);
        var t = new Thread(() => {
            q = new Quai { Fichier = fichier, AllowDrop = true, TopMost = true, FormBorderStyle = FormBorderStyle.None, StartPosition = FormStartPosition.Manual, Bounds = new Rectangle(0, 0, 120, 120), BackColor = Color.SteelBlue };
            q.Shown += (s, e) => { q.Milieu = new Point(60, 60); q.poignee = q.Handle; pret.Set(); };
            Application.Run(q);
        });
        t.SetApartmentState(ApartmentState.STA); t.IsBackground = true; t.Start(); pret.WaitOne(); return q;
    }
    public void Finir() { Invoke((Action)Close); }
    /* De vrais mouvements de souris : WinUI ignore un curseur simplement déplacé par SetCursorPos. */
    static void Aller(int x, int y) {
        var e = Screen.PrimaryScreen.Bounds;
        mouse_event(0x8001, (int)((x + 0.5) * 65536 / e.Width), (int)((y + 0.5) * 65536 / e.Height), 0, IntPtr.Zero);
    }
    [DllImport("kernel32.dll")] static extern uint SetThreadExecutionState(uint e);
    /* Écran en veille, Windows ne dessine plus les apps WinUI : on le réveille, puis on le garde allumé. */
    public static void Reveiller() { SetThreadExecutionState(0x80000003); mouse_event(1, 2, 0, 0, IntPtr.Zero); mouse_event(1, -2, 0, 0, IntPtr.Zero); Thread.Sleep(1500); }
    public static void Cliquer(int x, int y) {
        var avant = Cursor.Position; Aller(x, y); Thread.Sleep(100);
        mouse_event(2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(50); mouse_event(4, 0, 0, 0, IntPtr.Zero); Thread.Sleep(100); Cursor.Position = avant;
    }
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr apres, int x, int y, int l, int h, uint o);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr w, uint f);
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int k);
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr w, out int id);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out Rectangle r);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr w, System.Text.StringBuilder s, int max);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr w, int i);
    [DllImport("user32.dll")] static extern IntPtr GetTopWindow(IntPtr w);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr w, uint c);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    static string Decrire(IntPtr w) {
        var c = new System.Text.StringBuilder(200); GetClassName(w, c, 200); int id; GetWindowThreadProcessId(w, out id); Rectangle r; GetWindowRect(w, out r);
        string nom = "?"; try { nom = System.Diagnostics.Process.GetProcessById(id).ProcessName; } catch (Exception) { }
        return w + " « " + c + " » de " + nom + ", de " + r.X + "," + r.Y + " à " + r.Width + "," + r.Height + ((GetWindowLong(w, -20) & 8) != 0 ? ", toujours visible" : "");
    }
    /* Les fenêtres visibles, de la première à la dernière. */
    public static string Ordre() {
        string dit = ""; int n = 0;
        for (var w = GetTopWindow(IntPtr.Zero); w != IntPtr.Zero && n < 8; w = GetWindow(w, 2)) if (IsWindowVisible(w)) { dit += "\n    " + Decrire(w); n++; }
        return dit;
    }
    /* Attend que la souris soit libre et que rien ne couvre le carré. Rend sinon ce qui gêne. */
    public string Degager() {
        for (int i = 0; i < 100; i++) {
            if (GetAsyncKeyState(1) >= 0 && WindowFromPoint(Milieu) == poignee) return null;
            Thread.Sleep(50);
        }
        string dit = "bouton enfoncé : " + (GetAsyncKeyState(1) < 0) + ", écran " + Screen.PrimaryScreen.Bounds.Size + ", souris " + Cursor.Position;
        return dit + "\n    carré : " + Decrire(poignee) + "\n    dessus : " + Decrire(WindowFromPoint(Milieu)) + "\n  Fenêtres :" + Ordre();
    }
    /* Comme un utilisateur, ne lâche qu'une fois le dépôt accepté ; après 10 s, lâche quand même, et l'essai échoue. */
    public void Glisser(int x1, int y1, int x2, int y2, bool attendre) {
        var avant = Cursor.Position;
        Aller(x1, y1); Thread.Sleep(200); mouse_event(2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(250);
        /* Le clic peut faire passer une autre fenêtre devant RARAR, par exemple l'Explorateur : elle recevrait le fichier. */
        if (Vise != IntPtr.Zero) { SetWindowPos(Vise, (IntPtr)(-1), 0, 0, 0, 0, 0x13); SetWindowPos(Vise, (IntPtr)(-2), 0, 0, 0, 0, 0x13); }
        for (int i = 1; i <= 40; i++) { Aller(x1 + (x2 - x1) * i / 40, y1 + (y2 - y1) * i / 40); Thread.Sleep(20); }
        for (int i = 0; attendre && i < 200 && !Accepte; i++) { Aller(x2 + i % 2 * 4, y2); Thread.Sleep(50); }
        Thread.Sleep(500); var dessous = GetAncestor(WindowFromPoint(Cursor.Position), 2); Atteint = dessous == Vise; Cible = Decrire(dessous); mouse_event(4, 0, 0, 0, IntPtr.Zero); Thread.Sleep(200); Cursor.Position = avant;
    }
}
'@
$App = (Resolve-Path $App).Path; $Outil = (Resolve-Path $Outil).Path
New-Item -ItemType Directory -Force $Sortie | Out-Null; $Sortie = (Resolve-Path $Sortie).Path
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
    throw "Introuvable dans la fenêtre : $nom$(Constat)"
}
# Ce qu'il faut pour comprendre un échec à distance, sans la capture.
function Constat {
    $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')
    $vus = (Racine).FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { try { if ($_.Current.Name) { "$($_.Current.ControlType.ProgrammaticName.Split('.')[1]) « $($_.Current.Name) »" } } catch { } } | Select-Object -Unique -First 60
    $journal = Get-Content "$app2\Réglages\erreur.txt" -Raw -Encoding utf8 -ErrorAction Ignore
    $devant = [Fenetre]::GetForegroundWindow() -eq $script:p.MainWindowHandle
    "`n  Visible : $($vus -join ', ')`n  Journal : $journal`n  Administrateur : $admin, au premier plan : $devant$(if ($admin) { '. WinUI refuse le glisser-déposer en administrateur : voir session-ordinaire.ps1' })"
}
function Absent($nom, $secondes = 10) {
    $fin = (Get-Date).AddSeconds($secondes)
    while (Trouver $nom) { if ((Get-Date) -gt $fin) { Photo 'echec'; throw "Toujours présent : $nom" }; Start-Sleep -Milliseconds 150 }
}
function Motif($e, $motif) { $e.GetCurrentPattern($motif::Pattern) }
function Cliquer($nom, $type = 'Button') { (Motif (Attendre $nom $type) ([Windows.Automation.InvokePattern])).Invoke() }
# Le nom du bouton change avec la langue de Windows.
function Retour {
    for ($i = 0; $i -lt 50; $i++) {
        foreach ($e in (Racine).FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)) {
            try { if ($e.Current.ClassName -eq 'Button' -and $e.Current.AutomationId -like '*Back*') { (Motif $e ([Windows.Automation.InvokePattern])).Invoke(); return } } catch { }
        }
        Start-Sleep -Milliseconds 100
    }
    throw 'Bouton Retour introuvable'
}
function Choisir($nom) { (Motif (Attendre $nom 'ListItem') ([Windows.Automation.SelectionItemPattern])).Select() }
function Ecrire($nom, $texte) { (Motif (Attendre $nom 'Edit') ([Windows.Automation.ValuePattern])).SetValue($texte) }
function Photo($nom) {
    $script:p.Refresh(); $w = $script:p.MainWindowHandle; [Fenetre]::Montrer($w)
    Start-Sleep -Milliseconds 400   # Laisse finir les transitions.
    $r = New-Object Fenetre+Cadre
    if (![Fenetre]::GetWindowRect($w, [ref]$r)) { return }
    $image = New-Object Drawing.Bitmap ($r.D - $r.G), ($r.B - $r.H)
    $dessin = [Drawing.Graphics]::FromImage($image); $dc = $dessin.GetHdc()
    [void][Fenetre]::PrintWindow($w, $dc, 2); $dessin.ReleaseHdc($dc)
    # Sans la bordure invisible qui sert à redimensionner.
    $v = New-Object Fenetre+Cadre; [void][Fenetre]::DwmGetWindowAttribute($w, 9, [ref]$v, 16)
    $teintes = @{}
    for ($x = 40; $x -lt $image.Width - 160; $x += 23) { for ($y = 60; $y -lt $image.Height - 20; $y += 17) { $teintes[$image.GetPixel($x, $y).ToArgb()] = 1 } }
    if ($nom -ne 'echec') { Exiger ($teintes.Count -gt 3) "La fenêtre est vide sur la capture $nom" }
    $image.Clone((New-Object Drawing.Rectangle ($v.G - $r.G), ($v.H - $r.H), ($v.D - $v.G), ($v.B - $v.H)), $image.PixelFormat).Save("$Sortie\$nom.png")
}
function Devant {
    # Une autre fenêtre pourrait recevoir la saisie à sa place.
    for ($i = 0; $i -lt 5; $i++) {
        $script:p.Refresh(); $w = $script:p.MainWindowHandle
        [void][Fenetre]::SetForegroundWindow($w); Start-Sleep -Milliseconds 400
        if ([Fenetre]::GetForegroundWindow() -eq $w) { return }
        # Windows refuse parfois à un programme de changer la fenêtre active, jamais à un clic de souris.
        [Fenetre]::Montrer($w); $r = New-Object Fenetre+Cadre; [void][Fenetre]::GetWindowRect($w, [ref]$r)
        [Quai]::Cliquer([int](($r.G + $r.D) / 2), $r.H + 20); Start-Sleep -Milliseconds 400
        if ([Fenetre]::GetForegroundWindow() -eq $w) { return }
    }
    $id = 0; [void][Fenetre]::GetWindowThreadProcessId([Fenetre]::GetForegroundWindow(), [ref]$id); $autre = Get-Process -Id $id -ErrorAction Ignore
    Exiger $false "La fenêtre ne passe pas au premier plan, occupé par « $($autre.ProcessName) » ($($autre.MainWindowTitle))"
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
    if ($quoi -notmatch $Seulement) { return }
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

    [Quai]::Reveiller()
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
    if ($Saisie) {
        Verifier 'navigation au clavier' {
            Ecrire 'Rechercher' ''; Choisir 'Projet été, dossier*'
            Devant
            (Attendre 'Projet été, dossier*' 'ListItem').SetFocus()
            [Windows.Forms.SendKeys]::SendWait('{ENTER}'); [void](Attendre 'Budget.csv*' 'ListItem')
            [Windows.Forms.SendKeys]::SendWait('%{UP}'); [void](Attendre 'Projet été, dossier*' 'ListItem')
        }
    }
    if ($Saisie) {
        Verifier "glisser un fichier de l'archive vers un dossier" {
            $quai = [Quai]::Ouvrir("$projet\Budget.csv"); Devant
            try {
                Ecrire 'Rechercher' 'lisez'; $r = (Attendre 'lisez-moi.txt*' 'ListItem').Current.BoundingRectangle
                $quai.Glisser([int]($r.X + 80), [int]($r.Y + $r.Height / 2), $quai.Milieu.X, $quai.Milieu.Y, $true)
                for ($i = 0; $i -lt 50 -and !$quai.Recu; $i++) { Start-Sleep -Milliseconds 100 }
                Exiger ($quai.Recu -like 'lisez-moi.txt|Bonjour à tous*') "Reçu : $($quai.Recu). Formats vus : $($quai.Vu)$(Constat)"
            } finally { $quai.Finir() }
        }
        Verifier 'glisser un fichier de RARAR sur elle-même ne fait rien' {
            $quai = [Quai]::Ouvrir("$projet\Budget.csv"); Devant
            try {
                $r = (Attendre 'lisez-moi.txt*' 'ListItem').Current.BoundingRectangle; $x = [int]($r.X + 80); $y = [int]($r.Y + $r.Height / 2)
                $quai.Glisser($x, $y, $x + 60, $y + 200, $false); Start-Sleep 1
                [void](Attendre 'lisez-moi.txt*' 'ListItem'); Exiger (!(Trouver 'Compresser' 'Button')) 'RARAR a accepté son propre fichier'
            } finally { $quai.Finir() }
        }
        Verifier 'déposer un fichier dans RARAR' {
            $quai = [Quai]::Ouvrir("$projet\Budget.csv"); Devant
            try {
                $r = New-Object Fenetre+Cadre; [void][Fenetre]::GetWindowRect($script:p.MainWindowHandle, [ref]$r)
                # Sur un petit écran, RARAR couvre le carré : elle se range à côté, le temps de l'essai.
                [Fenetre]::Placer($script:p.MainWindowHandle, 180, $r.H, [Math]::Min($r.D - $r.G, [Windows.Forms.Screen]::PrimaryScreen.Bounds.Width - 180), $r.B - $r.H); Start-Sleep -Milliseconds 500
                $c = New-Object Fenetre+Cadre; [void][Fenetre]::GetWindowRect($script:p.MainWindowHandle, [ref]$c)
                $gene = $quai.Degager(); Exiger (!$gene) "Carré de départ inaccessible, $gene"
                $quai.Vise = $script:p.MainWindowHandle
                $quai.Glisser($quai.Milieu.X, $quai.Milieu.Y, [int](($c.G + $c.D) / 2), [int](($c.H + $c.B) / 2), $true)
                Exiger $quai.Atteint "RARAR introuvable sous la souris au moment de lâcher, le fichier est allé à : $($quai.Cible)`n  Fenêtres :$([Quai]::Ordre())"
                [Fenetre]::Placer($script:p.MainWindowHandle, $r.G, $r.H, $r.D - $r.G, $r.B - $r.H)
                try { [void](Attendre 'Budget.csv' 'ListItem') } catch { throw "Glisser $($quai.Etat), accepté : $($quai.Accepte). $_" }
                [void](Attendre 'Compresser' 'Button')
            } finally { $quai.Finir() }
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
    Verifier 'les 25 styles, puis le classique' {
        Regler 'Light'; Lancer; [void](Attendre 'Ouvrir une archive' 'Button')
        $noms = 'Liquid Glass', 'Liquid Glass Dark', 'Fluent Design', 'Mica', 'Acrylic', 'GNOME / Adwaita', 'Aurora Glass', 'Windows 95', 'Windows XP',
            'Windows 7 Aero', 'macOS Aqua', 'Ubuntu', 'Material You', 'OLED Black', 'RGB Gamer', 'Cyberpunk', 'Neon Purple', 'Matrix', 'Galaxy', 'Ocean',
            'Sunset', 'Dracula', 'Nord', 'Kabyle', 'RARAR Signature'
        foreach ($nom in $noms + 'Classique') {
            # Chaque style habille un écran neuf : c'est là qu'une ressource refusée par WinUI arrêterait l'app.
            Cliquer 'Réglages'; Choisir $nom; Start-Sleep -Milliseconds 400
            Retour; [void](Attendre 'Ouvrir une archive' 'Button'); Start-Sleep -Milliseconds 400
            Photo ('style-' + ($nom -replace '[ /]+', '-').ToLower())
        }
        Cliquer 'Réglages'; Choisir 'Cyberpunk'; Start-Sleep -Milliseconds 400; Fermer
        Exiger ((Get-Content "$app2\Réglages\reglages.json" -Raw | ConvertFrom-Json).Style -eq 'cyberpunk') 'Style non enregistré'
        Lancer; [void](Attendre 'Ouvrir une archive' 'Button'); Fermer
    }
    "$total essais de l'interface réussis. Captures : $Sortie"
}
finally {
    if ($script:p -and !$script:p.HasExited) { $script:p.Kill(); $script:p.WaitForExit() }
    Start-Sleep -Milliseconds 300
    Remove-Item $travail -Recurse -Force -ErrorAction Ignore
}
