using System.Collections.ObjectModel;
using Rarar.Engine;
using Rarar.Support;

namespace Rarar.Models;

public sealed partial class ComposeInput(string path) : Observable
{
    private long? size;
    public string Path { get; } = path;
    public string Name { get; } = System.IO.Path.GetFileName(path) is { Length: > 0 } name ? name : path;
    public long? Size { get => size; set { if (Set(ref size, value)) Raise(nameof(SizeText)); } }
    public override string ToString() => Name;
    public string SizeText => size?.AsFileSize() ?? "…";
}

/// <summary>Une archive en préparation : son contenu et ses réglages.</summary>
public sealed partial class ComposeModel : Observable
{
    private string name = "", folder, password = "", confirmation = "";
    private ArchiveFormat format;
    private CompressionLevel level;
    private bool encrypts;

    public ComposeModel(IReadOnlyList<string> paths, ArchiveFormat format, CompressionLevel level)
    {
        (this.format, this.level) = (format, level);
        var first = paths.Count > 0 ? paths[0] : null;
        folder = System.IO.Path.GetDirectoryName(first) ?? Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        name = DefaultName(paths);
        Add(paths);
    }

    public ObservableCollection<ComposeInput> Inputs { get; } = [];
    public string Name { get => name; set => Change(ref name, value, nameof(Name)); }
    public string Folder { get => folder; set => Change(ref folder, value, nameof(Folder)); }
    public ArchiveFormat Format { get => format; set => Change(ref format, value, nameof(Format)); }
    public CompressionLevel Level { get => level; set => Change(ref level, value, nameof(Level)); }
    public bool Encrypts { get => encrypts; set => Change(ref encrypts, value, nameof(Encrypts)); }
    public string Password { get => password; set => Change(ref password, value, nameof(Password)); }
    public string Confirmation { get => confirmation; set => Change(ref confirmation, value, nameof(Confirmation)); }

    /// <summary>Un seul élément donne son nom à l'archive. Même règle que le menu de l'Explorateur.</summary>
    public static string DefaultName(IReadOnlyList<string> paths)
    {
        if (paths.Count != 1) return "Archive";
        var single = Directory.Exists(paths[0]) ? System.IO.Path.GetFileName(paths[0]) : System.IO.Path.GetFileNameWithoutExtension(paths[0]);
        return single.Length > 0 ? single : "Archive";
    }

    public string FormatHint => format == ArchiveFormat.Zip ? "S’ouvre partout, sans rien installer." : "Plus compact, mais plus lent à créer.";
    public string EncryptionHint => format == ArchiveFormat.Zip
        ? "Chiffrement AES-256. Dans un ZIP, les noms des fichiers restent visibles."
        : "Chiffrement AES-256, noms des fichiers compris.";

    public string Summary
    {
        get
        {
            var count = Phrase.Count(Inputs.Count, "élément", "éléments");
            return Inputs.Any(i => i.Size is null) ? $"{count}  ·  calcul de la taille…" : $"{count}  ·  {Inputs.Sum(i => i.Size ?? 0).AsFileSize()}";
        }
    }

    private string Extension => format == ArchiveFormat.SevenZ ? ".7z" : ".zip";

    private string CleanName
    {
        get
        {
            var n = name.Trim();
            // Ne pas doubler une extension déjà tapée.
            if (n.EndsWith(Extension, StringComparison.OrdinalIgnoreCase)) n = n[..^Extension.Length];
            return n.TrimEnd('.', ' ');
        }
    }

    /// <summary>Ce qui empêche de lancer la compression, vide si tout est prêt.</summary>
    public string Problem
    {
        get
        {
            if (Inputs.Count == 0) return "Ajouter au moins un fichier.";
            if (CleanName.Length == 0) return "Donner un nom à l’archive.";
            if (CleanName.IndexOfAny(System.IO.Path.GetInvalidFileNameChars()) >= 0) return "Ce nom contient un caractère interdit : \\ / : * ? \" < > |";
            if (!encrypts) return "";
            if (password.Length == 0) return "Choisir un mot de passe.";
            return password != confirmation ? "Les deux mots de passe sont différents." : "";
        }
    }

    public bool IsReady => Problem.Length == 0;

    public void Add(IReadOnlyList<string> paths)
    {
        var known = Inputs.Select(i => i.Path).ToHashSet(StringComparer.OrdinalIgnoreCase);
        foreach (var path in paths.Where(known.Add))
        {
            var input = new ComposeInput(path);
            Inputs.Add(input);
            _ = MeasureAsync(input);
        }
        RaiseState();
    }

    public void Remove(ComposeInput input)
    {
        Inputs.Remove(input);
        RaiseState();
    }

    /// <summary>Le moteur numérote lui-même l'archive si le nom est déjà pris.</summary>
    public CreateRequest Request(bool excludeJunk) => new(new(
        Inputs.Select(i => i.Path).ToList(), System.IO.Path.Combine(folder, CleanName + Extension), format, level,
        encrypts ? password : null, excludeJunk));

    private async Task MeasureAsync(ComposeInput input)
    {
        input.Size = await Task.Run(() => Measure(input.Path));
        Raise(nameof(Summary));
    }

    private static long Measure(string path)
    {
        try
        {
            if (!Directory.Exists(path)) return new FileInfo(path).Length;
            var options = new EnumerationOptions { RecurseSubdirectories = true, IgnoreInaccessible = true, AttributesToSkip = FileAttributes.ReparsePoint };
            return new DirectoryInfo(path).EnumerateFiles("*", options).Sum(f => f.Length);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return 0; }
    }

    private void Change<T>(ref T field, T value, string property)
    {
        if (Set(ref field, value, property)) RaiseState();
    }

    private void RaiseState() => Raise(nameof(Summary), nameof(Problem), nameof(IsReady), nameof(FormatHint), nameof(EncryptionHint));
}
