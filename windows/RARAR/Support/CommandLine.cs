namespace Rarar.Support;

public enum LaunchAction { None, Receive, Open, Extract, ExtractTo, Test, Zip, SevenZ, Compress, Register, Unregister }

/// <summary>Ce que demande une ligne de commande : double-clic, menu de l'Explorateur ou installateur.</summary>
public sealed record LaunchRequest(LaunchAction Action, IReadOnlyList<string> Paths)
{
    // Options envoyées par `rarar-shell` (voir engine/crates/rarar-shell/src/menu.rs).
    private static readonly Dictionary<string, LaunchAction> Options = new()
    {
        ["--ouvrir"] = LaunchAction.Open,
        ["--extraire"] = LaunchAction.Extract,
        ["--extraire-vers"] = LaunchAction.ExtractTo,
        ["--verifier"] = LaunchAction.Test,
        ["--zip"] = LaunchAction.Zip,
        ["--7z"] = LaunchAction.SevenZ,
        ["--compresser"] = LaunchAction.Compress,
        ["--integrer"] = LaunchAction.Register,
        ["--retirer"] = LaunchAction.Unregister,
    };

    public static LaunchRequest Parse(IReadOnlyList<string> arguments)
    {
        LaunchAction? action = null;
        List<string> paths = [];
        for (var i = 0; i < arguments.Count; i++)
        {
            if (Options.TryGetValue(arguments[i], out var found)) action = found;
            else if (arguments[i] == "--liste" && i + 1 < arguments.Count) paths.AddRange(ReadList(arguments[++i]));
            else if (arguments[i].Length > 0) paths.Add(arguments[i]);
        }
        // Une autre instance peut avoir un dossier courant différent : les chemins partent complets.
        var full = paths.Select(p => Path.GetFullPath(p)).ToList();
        return new(action ?? (full.Count > 0 ? LaunchAction.Receive : LaunchAction.None), full);
    }

    private static IEnumerable<string> ReadList(string file)
    {
        string[] lines;
        try { lines = File.ReadAllLines(file); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return []; }
        // N'efface que ce que l'extension de l'Explorateur a créé.
        var name = Path.GetFileName(file);
        if (name.StartsWith("rarar-", StringComparison.Ordinal) && name.EndsWith(".liste", StringComparison.Ordinal))
        {
            try { File.Delete(file); } catch (IOException) { }
        }
        return lines.Where(l => l.Length > 0);
    }

    /// <summary>Forme transmise à l'instance déjà ouverte.</summary>
    public string Encode() => string.Join('\0', Paths.Prepend(Action.ToString()));

    public static LaunchRequest Decode(string text)
    {
        var parts = text.Split('\0');
        return new(Enum.TryParse<LaunchAction>(parts[0], out var a) ? a : LaunchAction.None, parts[1..]);
    }
}

public static class Archives
{
    /// <summary>Extensions reconnues par le moteur (<c>detect.rs</c>).</summary>
    public static readonly string[] Extensions = [".rar", ".zip", ".7z", ".tar", ".gz", ".tgz", ".zst", ".zstd", ".tzst"];

    public static bool IsArchive(string path)
    {
        var ext = Path.GetExtension(path).ToLowerInvariant();
        // Les autres volumes d'un RAR découpé : film.r00, film.r01…
        return Extensions.Contains(ext) || (ext.Length == 4 && ext[1] == 'r' && char.IsAsciiDigit(ext[2]) && char.IsAsciiDigit(ext[3]));
    }
}
