using System.Text.Json;
using System.Text.Json.Serialization;
using Rarar.Engine;

namespace Rarar.Support;

[JsonConverter(typeof(JsonStringEnumConverter<AppTheme>))]
public enum AppTheme { System, Light, Dark }

[JsonConverter(typeof(JsonStringEnumConverter<Material>))]
public enum Material { Mica, MicaAlt, Acrylic }

/// <summary>Réglages, enregistrés en JSON. La version portable les garde à côté d'elle.</summary>
public sealed class Preferences
{
    public AppTheme Theme { get; set; } = AppTheme.System;
    /// <summary>Un des 25 styles du moteur. Aucun : l'apparence de Windows, selon les deux réglages voisins.</summary>
    public string? Style { get; set; }
    /// <summary>Transparences, ombres, lueurs et animations des styles.</summary>
    public bool Effects { get; set; } = true;
    public Material Material { get; set; } = Material.Mica;
    public bool RevealWhenDone { get; set; } = true;
    public bool ExcludeJunk { get; set; } = true;
    public bool ExtractOnOpen { get; set; }
    public bool ShowPreview { get; set; } = true;
    public ArchiveFormat Format { get; set; } = ArchiveFormat.Zip;
    public CompressionLevel Level { get; set; } = CompressionLevel.Normal;
    public List<string> Recents { get; set; } = [];

    /// <summary>Présent seulement dans le ZIP de la version portable.</summary>
    public static bool IsPortable { get; } = File.Exists(Path.Combine(AppContext.BaseDirectory, "RARAR.portable"));

    public static string Folder { get; } = IsPortable
        ? Path.Combine(AppContext.BaseDirectory, "Réglages")
        : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "RARAR");

    private static string DefaultFile => Path.Combine(Folder, "reglages.json");

    public static Preferences Load(string? file = null)
    {
        try { return JsonSerializer.Deserialize(File.ReadAllText(file ?? DefaultFile), PreferencesJson.Default.Preferences) ?? new(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException) { return new(); }
    }

    public void Save(string? file = null)
    {
        file ??= DefaultFile;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(file)!);
            // Écrit à part puis remplace : une coupure ne laisse jamais un fichier à moitié écrit.
            File.WriteAllText(file + ".tmp", JsonSerializer.Serialize(this, PreferencesJson.Default.Preferences));
            File.Move(file + ".tmp", file, true);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    public void AddRecent(string path)
    {
        Recents.RemoveAll(r => r.Equals(path, StringComparison.OrdinalIgnoreCase));
        Recents.Insert(0, path);
        if (Recents.Count > 10) Recents.RemoveRange(10, Recents.Count - 10);
        Save();
    }
}

[JsonSourceGenerationOptions(WriteIndented = true)]
[JsonSerializable(typeof(Preferences))]
internal sealed partial class PreferencesJson : JsonSerializerContext;
