using System.Globalization;
using Rarar.Engine;
using Rarar.Support;

namespace Rarar.Models;

public enum SortColumn { Name, Size, Packed, Modified }

public sealed record PathPart(string Name, string Path)
{
    // Lu par le Narrateur.
    public override string ToString() => Name;
}

/// <summary>L'archive ouverte dans la fenêtre : dossier affiché, recherche et tri.</summary>
public sealed partial class ArchiveModel : Observable
{
    // « page 2 » avant « page 10 », comme dans l'Explorateur.
    private static readonly StringComparer Names =
        CultureInfo.CurrentCulture.CompareInfo.GetStringComparer(CompareOptions.IgnoreCase | CompareOptions.NumericOrdering);

    private string? password;
    private string search = "";
    private IReadOnlyList<ArchiveItem> rows = [];

    public ArchiveModel(string path, ArchiveListing listing, ArchiveTree tree, string? password)
    {
        (Path, Listing, Tree, this.password) = (path, listing, tree, password);
        Refresh();
    }

    public string Path { get; }
    public ArchiveListing Listing { get; }
    public ArchiveTree Tree { get; }
    public string Name => System.IO.Path.GetFileName(Path);
    public string Directory => System.IO.Path.GetDirectoryName(Path) ?? Path;
    public string Folder { get; private set; } = "";
    public SortColumn Sort { get; private set; } = SortColumn.Name;
    public bool Descending { get; private set; }

    /// <summary>Retenu seulement tant que l'archive est ouverte, jamais enregistré.</summary>
    public string? Password
    {
        get => password;
        set { if (Set(ref password, value)) Raise(nameof(IsLocked)); }
    }

    public bool IsLocked => Listing.HasEncryptedEntries && password is null;
    public IReadOnlyList<ArchiveItem> Rows { get => rows; private set => Set(ref rows, value); }

    public string Search
    {
        get => search;
        set { if (Set(ref search, value)) Refresh(); }
    }

    public bool IsSearching => !string.IsNullOrWhiteSpace(search);

    public string Summary
    {
        get
        {
            List<string> parts = [Listing.FormatLabel, Phrase.Files(Listing.FileCount), (Listing.TotalUncompressed ?? Listing.ArchiveSize).AsFileSize()];
            if (Listing.HasEncryptedEntries) parts.Add("chiffrée");
            return string.Join("  ·  ", parts);
        }
    }

    /// <summary>La recherche couvre le dossier affiché et ses sous-dossiers : le champ le dit.</summary>
    public string SearchPrompt => Folder.Length == 0 ? "Rechercher" : $"Rechercher dans {Folder[(Folder.LastIndexOf('/') + 1)..]}";

    /// <summary>Dossiers traversés, de la racine au dossier affiché.</summary>
    public IReadOnlyList<PathPart> PathParts
    {
        get
        {
            List<PathPart> parts = [new(Name, "")];
            var path = "";
            foreach (var name in Folder.Split('/', StringSplitOptions.RemoveEmptyEntries))
            {
                path = path.Length == 0 ? name : $"{path}/{name}";
                parts.Add(new(name, path));
            }
            return parts;
        }
    }

    public void Enter(string folder)
    {
        search = "";
        Folder = folder;
        Raise(nameof(Search), nameof(Folder), nameof(PathParts), nameof(SearchPrompt));
        Refresh();
    }

    public void SortBy(SortColumn column)
    {
        Descending = Sort == column && !Descending;
        Sort = column;
        Raise(nameof(Sort));
        Refresh();
    }

    private void Refresh()
    {
        var text = search.Trim();
        var items = text.Length == 0 ? Tree.ContentsOf(Folder) : Tree.Search(text, Folder);
        // Les dossiers restent groupés en tête, quel que soit le tri.
        var grouped = items.OrderBy(i => !i.IsFolder);
        var sorted = (Sort, Descending) switch
        {
            (SortColumn.Size, false) => grouped.ThenBy(i => i.Size ?? -1),
            (SortColumn.Size, true) => grouped.ThenByDescending(i => i.Size ?? -1),
            (SortColumn.Packed, false) => grouped.ThenBy(i => i.PackedSize ?? -1),
            (SortColumn.Packed, true) => grouped.ThenByDescending(i => i.PackedSize ?? -1),
            (SortColumn.Modified, false) => grouped.ThenBy(i => i.Modified ?? DateTimeOffset.MinValue),
            (SortColumn.Modified, true) => grouped.ThenByDescending(i => i.Modified ?? DateTimeOffset.MinValue),
            (_, true) => grouped.ThenByDescending(i => i.Name, Names),
            _ => grouped.ThenBy(i => i.Name, Names),
        };
        var list = sorted.ThenBy(i => i.Name, Names).ToList();
        foreach (var item in list) item.Location = text.Length == 0 ? "" : item.Parent;
        Rows = list;
    }
}
