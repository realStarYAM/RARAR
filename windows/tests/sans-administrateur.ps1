<#
    Lance un script PowerShell comme le ferait un utilisateur ordinaire, même depuis un compte administrateur.
      .\sans-administrateur.ps1 essai.ps1 [paramètres du script]
    Les machines de GitHub exécutent tout en administrateur. Or Windows y ignore les menus installés pour
    un seul utilisateur, et WinUI n'y accepte pas le glisser-déposer : l'essai ne ressemblerait pas à un vrai PC.
#>
$ErrorActionPreference = 'Stop'
$script, $suite = $args
$script = (Resolve-Path $script).Path
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')
Add-Type @'
using System; using System.ComponentModel; using System.Runtime.InteropServices; using System.Security.AccessControl; using System.Security.Principal; using System.Text;
public static class Ordinaire {
    [StructLayout(LayoutKind.Sequential)] struct Demarrage { public int cb; public IntPtr a, bureau, titre; public int x, y, l, h, cx, cy, f, drapeaux; public short montrer, r; public IntPtr r2, entree, sortie, erreur; }
    [StructLayout(LayoutKind.Sequential)] struct Processus { public IntPtr p, t; public int pid, tid; }
    [StructLayout(LayoutKind.Sequential)] struct SidEtAttributs { public IntPtr sid; public uint attributs; }
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool SaferCreateLevel(uint portee, uint niveau, uint ouvrir, out IntPtr n, IntPtr r);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool SaferComputeTokenFromLevel(IntPtr n, IntPtr jeton, out IntPtr res, uint f, IntPtr r);
    [DllImport("advapi32.dll")] static extern bool SaferCloseLevel(IntPtr n);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool SetTokenInformation(IntPtr j, int classe, IntPtr v, int taille);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessAsUser(IntPtr j, string app, StringBuilder ligne, IntPtr p, IntPtr t, bool herite, uint f, IntPtr env, string dossier, ref Demarrage d, out Processus r);
    [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
    [DllImport("kernel32.dll")] static extern bool SetHandleInformation(IntPtr h, uint masque, uint f);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out int code);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    static void Exiger(bool ok, string quoi) { if (!ok) throw new Win32Exception(Marshal.GetLastWin32Error(), quoi + " : " + new Win32Exception(Marshal.GetLastWin32Error()).Message); }
    static IntPtr Copier(byte[] o) { IntPtr p = Marshal.AllocHGlobal(o.Length); Marshal.Copy(o, 0, p, o.Length); return p; }
    public static int Lancer(string ligne, string dossier) {
        IntPtr niveau, jeton; Processus r;
        Exiger(SaferCreateLevel(2, 0x20000, 1, out niveau, IntPtr.Zero), "SaferCreateLevel");
        Exiger(SaferComputeTokenFromLevel(niveau, IntPtr.Zero, out jeton, 0, IntPtr.Zero), "SaferComputeTokenFromLevel"); SaferCloseLevel(niveau);
        /* Niveau d'intégrité « moyen », celui de l'Explorateur. */
        var sid = new SecurityIdentifier("S-1-16-8192"); var o = new byte[sid.BinaryLength]; sid.GetBinaryForm(o, 0);
        var marque = new SidEtAttributs { sid = Copier(o), attributs = 0x20 }; IntPtr m = Marshal.AllocHGlobal(Marshal.SizeOf(marque)); Marshal.StructureToPtr(marque, m, false);
        Exiger(SetTokenInformation(jeton, 25, m, Marshal.SizeOf(marque) + o.Length), "Niveau d'intégrité");
        /* Ce qu'il crée appartient à l'utilisateur, plus au groupe des administrateurs. */
        var moi = WindowsIdentity.GetCurrent().User; o = new byte[moi.BinaryLength]; moi.GetBinaryForm(o, 0);
        IntPtr p = Marshal.AllocHGlobal(IntPtr.Size); Marshal.WriteIntPtr(p, Copier(o));
        Exiger(SetTokenInformation(jeton, 4, p, IntPtr.Size), "Propriétaire");
        var acl = new RawAcl(2, 2);
        acl.InsertAce(0, new CommonAce(AceFlags.None, AceQualifier.AccessAllowed, 0x10000000, moi, false, null));
        acl.InsertAce(1, new CommonAce(AceFlags.None, AceQualifier.AccessAllowed, 0x10000000, new SecurityIdentifier("S-1-5-18"), false, null));
        o = new byte[acl.BinaryLength]; acl.GetBinaryForm(o, 0); Marshal.WriteIntPtr(p, Copier(o));
        Exiger(SetTokenInformation(jeton, 6, p, IntPtr.Size), "Droits par défaut");
        var d = new Demarrage { drapeaux = 0x100, entree = GetStdHandle(-10), sortie = GetStdHandle(-11), erreur = GetStdHandle(-12) }; d.cb = Marshal.SizeOf(d);
        foreach (var h in new[] { d.entree, d.sortie, d.erreur }) SetHandleInformation(h, 1, 1);
        Exiger(CreateProcessAsUser(jeton, null, new StringBuilder(ligne), IntPtr.Zero, IntPtr.Zero, true, 0x08000000, IntPtr.Zero, dossier, ref d, out r), "CreateProcessAsUser");
        WaitForSingleObject(r.p, 0xFFFFFFFF); int code; GetExitCodeProcess(r.p, out code); CloseHandle(r.p); CloseHandle(r.t); CloseHandle(jeton); return code;
    }
}
'@
$texte = @($suite | ForEach-Object { if ("$_" -match '[\s"]') { '"{0}"' -f "$_" } else { "$_" } }) -join ' '
"Essai en utilisateur ordinaire (compte administrateur : $admin) : $(Split-Path $script -Leaf) $texte"
[Console]::Out.Flush()
$ici = (Get-Location -PSProvider FileSystem).ProviderPath
$code = [Ordinaire]::Lancer("`"$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe`" -NoProfile -STA -ExecutionPolicy Bypass -File `"$script`" $texte", $ici)
exit $code
