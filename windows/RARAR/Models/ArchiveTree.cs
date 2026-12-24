using System.Globalization;
using Rarar.Engine;
using Rarar.Support;

namespace Rarar.Models;

/// <summary>Un fichier ou un dossier de l'archive, tel qu'affiché.</summary>
public sealed partial class ArchiveItem
{
    /// <summary>Chemin complet dans l'archive.</summary>
    public required string Id { get; init; }
    public required bool IsFolder { get; init; }
    public bool IsLink { get; init; }
    public long? Size { get; set; }
    public long? PackedSize { get; set; }
    public DateTimeOffset? Modified { get; set; }
    public bool Encrypted { get; init; }
    /// <summary>Dossier où se trouve l'élément, rempli pendant une recherche.</summary>
    public string Location { get; set; } = "";

    public string Name => Id[(Id.LastIndexOf('/') + 1)..];
    public string Parent => ParentOf(Id);
    public string Extension => IsFolder ? "" : Path.GetExtension(Name).ToLowerInvariant();

    public string SizeText => Size?.AsFileSize() ?? "—";
    public string PackedText => PackedSize?.AsFileSize() ?? "—";
    public string ModifiedText => Modified?.ToLocalTime().ToString("g", CultureInfo.CurrentCulture) ?? "—";
    public bool HasLocation => Location.Length > 0;

    /// <summary>Lu par le Narrateur.</summary>
    public override string ToString() => $"{Name}, {(IsFolder ? "dossier, " : "")}{SizeText}";

    public static string ParentOf(string path) => path.LastIndexOf('/') is var i and >= 0 ? path[..i] : "";
}

/// <summary>Arborescence reconstruite à partir de la liste à plat du moteur.</summary>
public sealed class ArchiveTree
{
    private readonly Dictionary<string, List<ArchiveItem>> children = [];

    public IReadOnlyList<ArchiveItem> All { get; }

    public ArchiveTree(IReadOnlyList<ArchiveEntry> entries)
    {
        var items = new Dictionary<string, ArchiveItem>(entries.Count);
        var order = new List<ArchiveItem>(entries.Count);

        // Beaucoup d'archives ne déclarent pas leurs dossiers : on les déduit des chemins.
        void AddFolder(string path)
        {
            while (path.Length > 0 && !items.ContainsKey(path))
            {
                var folder = new ArchiveItem { Id = path, IsFolder = true, Size = 0 };
                items[path] = folder;
                order.Add(folder);
                path = folder.Parent;
            }
        }

        foreach (var e in entries)
        {
            DateTimeOffset? date = e.Modified is { } s and > -62_135_596_800 and < 253_402_300_800
                ? DateTimeOffset.FromUnixTimeSeconds(s) : null;
            if (e.IsDir)
            {
                AddFolder(e.Path);
                items[e.Path].Modified = date;
                continue;
            }
            var item = new ArchiveItem
            {
                Id = e.Path, IsFolder = false, IsLink = e.IsLink, Size = e.Size, PackedSize = e.CompressedSize,
                Modified = date, Encrypted = e.Encrypted,
            };
            if (!items.TryAdd(e.Path, item)) continue;
            order.Add(item);
            AddFolder(item.Parent);
            for (var parent = item.Parent; parent.Length > 0; parent = ArchiveItem.ParentOf(parent))
            {
                if (items[parent] is not { IsFolder: true } folder) continue;
                folder.Size += e.Size ?? 0;
                if (e.CompressedSize is { } packed) folder.PackedSize = (folder.PackedSize ?? 0) + packed;
            }
        }
        All = order;
        foreach (var item in order)
        {
            if (!children.TryGetValue(item.Parent, out var list)) children[item.Parent] = list = [];
            list.Add(item);
        }
    }

    public IReadOnlyList<ArchiveItem> ContentsOf(string folder) => children.GetValueOrDefault(folder) ?? [];

    /// <summary>Cherche dans ce dossier et ses sous-dossiers, sans tenir compte des accents ni de la casse.</summary>
    public IEnumerable<ArchiveItem> Search(string text, string folder)
    {
        var prefix = folder.Length == 0 ? "" : folder + "/";
        var compare = CultureInfo.CurrentCulture.CompareInfo;
        return All.Where(i => i.Id.StartsWith(prefix, StringComparison.Ordinal)
            && compare.IndexOf(i.Name, text, CompareOptions.IgnoreCase | CompareOptions.IgnoreNonSpace) >= 0);
    }
}
