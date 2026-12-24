using System.Diagnostics;
using Rarar.Engine;

namespace Rarar.Models;

/// <summary>Extrait des éléments isolés dans un dossier temporaire, pour les ouvrir ou les faire glisser.</summary>
public static class ExtractedItems
{
    private static readonly string Root = Path.Combine(Path.GetTempPath(), "RARAR");
    private static readonly string Mine = Path.Combine(Root, Environment.ProcessId.ToString());

    /// <summary>Efface les dossiers des lancements précédents, puis le nôtre à la fermeture.</summary>
    public static void RemoveOld()
    {
        if (!Directory.Exists(Root)) return;
        foreach (var folder in Directory.EnumerateDirectories(Root))
        {
            if (int.TryParse(Path.GetFileName(folder), out var pid) && pid != Environment.ProcessId && !IsRarar(pid)) Remove(folder);
        }
    }

    public static void RemoveMine() => Remove(Mine);

    private static bool IsRarar(int pid)
    {
        try { return Process.GetProcessById(pid).ProcessName.Equals("RARAR", StringComparison.OrdinalIgnoreCase); }
        catch (Exception e) when (e is ArgumentException or InvalidOperationException) { return false; }
    }

    private static void Remove(string folder)
    {
        // Un fichier encore ouvert dans un autre programme partira la prochaine fois.
        try { if (Directory.Exists(folder)) Directory.Delete(folder, true); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    /// <summary>Rend l'emplacement de l'élément extrait. Échoue avec <see cref="EngineFailure.NotExtracted"/> s'il ne donne rien à ouvrir.</summary>
    public static async Task<string> ExtractAsync(ArchiveItem item, string archive, string? password, CancellationToken cancel = default)
    {
        var target = Path.Combine(Mine, Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(target);
        try
        {
            await RararEngine.RunAsync(new ExtractRequest(new(archive, ExtractTarget.Custom(target), password, new[] { item.Id }, !item.IsFolder)), cancel);
            // Le moteur adapte les noms interdits sous Windows. Un seul élément a été demandé : chaque
            // dossier traversé n'en contient donc qu'un, quel que soit son nom.
            var path = target;
            foreach (var _ in item.Id.Split('/'))
            {
                // Vide : Windows refuse souvent de créer un lien symbolique, et le moteur le laisse alors
                // de côté sans échouer. Quand il est créé, sa cible n'est pas extraite avec lui.
                path = Directory.EnumerateFileSystemEntries(path).SingleOrDefault() ?? throw EngineFailure.NotExtracted.ToException();
                if (new FileInfo(path).LinkTarget is not null) throw EngineFailure.NotExtracted.ToException();
            }
            return path;
        }
        catch
        {
            Remove(target);
            throw;
        }
    }
}
