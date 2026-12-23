using System.Runtime.InteropServices;
using Microsoft.Win32;

namespace Rarar.Support;

/// <summary>
/// Menu contextuel et « Ouvrir avec », pour la version installée et la version portable. Tout est
/// écrit dans la partie du registre propre à l'utilisateur : ni administrateur, ni effet sur les autres
/// comptes. Le paquet MSIX, lui, déclare la même chose dans son manifeste.
/// </summary>
internal static partial class ShellIntegration
{
    /// <summary>À garder identique dans engine/crates/rarar-shell/src/server.rs.</summary>
    private const string Clsid = "{7E0B8C52-3D7A-4B7E-9C1F-52A4E1D0A7A2}";
    private const string ProgId = "RARAR.Archive";
    private const string Classes = @"Software\Classes\";
    private const string Capabilities = @"Software\RARAR\Capabilities";
    private static readonly string[] MenuKeys = [@"*\shell\RARAR", @"Directory\shell\RARAR", @"Drive\shell\RARAR"];

    private static string App => Environment.ProcessPath!;
    private static string Library => Path.Combine(AppContext.BaseDirectory, "rarar_shell.dll");

    /// <summary>Lancé depuis le paquet MSIX : Windows gère l'intégration.</summary>
    public static bool IsPackaged
    {
        get { uint length = 0; return GetCurrentPackageFullName(ref length, 0) != 15700; }
    }

    /// <summary>Vrai si le menu mène à cette copie de RARAR.</summary>
    public static bool IsRegistered
    {
        get
        {
            using var key = Registry.CurrentUser.OpenSubKey($@"{Classes}CLSID\{Clsid}\InprocServer32");
            return Library.Equals(key?.GetValue(null) as string, StringComparison.OrdinalIgnoreCase);
        }
    }

    public static void Register()
    {
        if (IsPackaged) return;
        Write($@"{Classes}CLSID\{Clsid}", null, "RARAR");
        Write($@"{Classes}CLSID\{Clsid}\InprocServer32", null, Library);
        Write($@"{Classes}CLSID\{Clsid}\InprocServer32", "ThreadingModel", "Apartment");
        foreach (var menu in MenuKeys)
        {
            Write(Classes + menu, "MUIVerb", "RARAR");
            Write(Classes + menu, "ExplorerCommandHandler", Clsid);
        }

        // « Ouvrir avec » et Paramètres > Applications par défaut. Le choix reste à l'utilisateur.
        Write(Classes + ProgId, null, "Archive");
        Write($@"{Classes}{ProgId}\DefaultIcon", null, $"\"{App}\",0");
        Write($@"{Classes}{ProgId}\shell\open\command", null, $"\"{App}\" \"%1\"");
        Write(Capabilities, "ApplicationName", "RARAR");
        Write(Capabilities, "ApplicationDescription", "Deux amis, une compression.");
        foreach (var ext in Archives.Extensions)
        {
            Write($@"{Classes}{ext}\OpenWithProgids", ProgId, "");
            Write($@"{Capabilities}\FileAssociations", ext, ProgId);
        }
        Write(@"Software\RegisteredApplications", "RARAR", Capabilities);
        Refresh();
    }

    public static void Unregister()
    {
        // Une autre copie de RARAR a pris la suite : ne pas casser son menu.
        if (IsPackaged || !IsRegistered) return;
        foreach (var key in MenuKeys.Append($@"CLSID\{Clsid}").Append(ProgId))
            Registry.CurrentUser.DeleteSubKeyTree(Classes + key, false);
        foreach (var ext in Archives.Extensions)
        {
            using var key = Registry.CurrentUser.OpenSubKey($@"{Classes}{ext}\OpenWithProgids", true);
            key?.DeleteValue(ProgId, false);
        }
        using (var apps = Registry.CurrentUser.OpenSubKey(@"Software\RegisteredApplications", true)) apps?.DeleteValue("RARAR", false);
        Registry.CurrentUser.DeleteSubKeyTree(@"Software\RARAR", false);
        Refresh();
    }

    private static void Write(string key, string? name, string value)
    {
        using var k = Registry.CurrentUser.CreateSubKey(key);
        k.SetValue(name, value);
    }

    private static void Refresh() => SHChangeNotify(0x08000000, 0, 0, 0);

    [LibraryImport("shell32.dll")] private static partial void SHChangeNotify(int what, uint flags, nint a, nint b);
    [LibraryImport("kernel32.dll")] private static partial int GetCurrentPackageFullName(ref uint length, nint name);
}
