using System.Text.Json.Serialization;

namespace Rarar.Engine;

// Types échangés en JSON avec le moteur Rust. Les noms suivent `rarar-core/src/model.rs`.

[JsonConverter(typeof(JsonStringEnumConverter<ArchiveFormat>))]
public enum ArchiveFormat
{
    [JsonStringEnumMemberName("zip")] Zip,
    [JsonStringEnumMemberName("7z")] SevenZ,
    [JsonStringEnumMemberName("rar")] Rar,
    [JsonStringEnumMemberName("tar")] Tar,
    [JsonStringEnumMemberName("tar_gz")] TarGz,
    [JsonStringEnumMemberName("tar_zst")] TarZst,
    [JsonStringEnumMemberName("gz")] Gz,
    [JsonStringEnumMemberName("zst")] Zst,
}

[JsonConverter(typeof(JsonStringEnumConverter<CompressionLevel>))]
public enum CompressionLevel
{
    [JsonStringEnumMemberName("store")] Store,
    [JsonStringEnumMemberName("fast")] Fast,
    [JsonStringEnumMemberName("normal")] Normal,
    [JsonStringEnumMemberName("maximum")] Maximum,
}

[JsonConverter(typeof(JsonStringEnumConverter<StyleMaterial>))]
public enum StyleMaterial
{
    [JsonStringEnumMemberName("solid")] Solid,
    [JsonStringEnumMemberName("mica")] Mica,
    [JsonStringEnumMemberName("acrylic")] Acrylic,
}

[JsonConverter(typeof(JsonStringEnumConverter<StyleControls>))]
public enum StyleControls
{
    [JsonStringEnumMemberName("flat")] Flat,
    [JsonStringEnumMemberName("fluent")] Fluent,
    [JsonStringEnumMemberName("glass")] Glass,
    [JsonStringEnumMemberName("bevel")] Bevel,
    [JsonStringEnumMemberName("gloss")] Gloss,
    [JsonStringEnumMemberName("tonal")] Tonal,
    [JsonStringEnumMemberName("neon")] Neon,
}

[JsonConverter(typeof(JsonStringEnumConverter<StyleShadow>))]
public enum StyleShadow
{
    [JsonStringEnumMemberName("none")] None,
    [JsonStringEnumMemberName("soft")] Soft,
    [JsonStringEnumMemberName("deep")] Deep,
    [JsonStringEnumMemberName("glow")] Glow,
}

/// <summary>Un des 25 styles, décrits dans `rarar-core/src/themes.rs`.</summary>
public sealed record AppStyle(
    string Id, string Name, bool Dark, IReadOnlyList<string> Background, string Surface, string Text, string Secondary,
    string Accent, string OnAccent, string Link, IReadOnlyList<string> Signature, byte Radius, StyleMaterial Material, byte Opacity,
    StyleControls Controls, byte ControlRadius, string Border, byte CardOpacity, StyleShadow Shadow, int Motion);

public sealed record ArchiveEntry(
    string Path, bool IsDir, bool IsLink, long? Size, long? CompressedSize, long? Modified, bool Encrypted);

public sealed record ArchiveListing(
    ArchiveFormat Format, string FormatLabel, long ArchiveSize, long? TotalUncompressed, int FileCount,
    int FolderCount, bool HasEncryptedEntries, bool Solid, IReadOnlyList<ArchiveEntry> Entries);

public sealed record JobProgress(
    string CurrentFile = "", long FilesDone = 0, long FilesTotal = 0, long BytesDone = 0, long ElapsedMs = 0,
    long? EtaMs = null, double Speed = 0, double? Percent = null);

public sealed record JobSummary(
    string OutputPath, long FilesProcessed, long BytesProcessed, long? ArchiveSize, long Skipped, long ElapsedMs);

[JsonConverter(typeof(JsonStringEnumConverter<JobState>))]
public enum JobState
{
    [JsonStringEnumMemberName("running")] Running,
    [JsonStringEnumMemberName("paused")] Paused,
    [JsonStringEnumMemberName("finished")] Finished,
    [JsonStringEnumMemberName("failed")] Failed,
    [JsonStringEnumMemberName("cancelled")] Cancelled,
}

public sealed record JobStatus(JobState State, JobProgress Progress, JobSummary? Summary, EngineFailure? Error);

[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(TextPreview), "text")]
[JsonDerivedType(typeof(ImagePreview), "image")]
[JsonDerivedType(typeof(BinaryPreview), "binary")]
public abstract record PreviewContent;
public sealed record TextPreview(
    string Text, bool Truncated, [property: JsonPropertyName("total_size")] long TotalSize) : PreviewContent;
public sealed record ImagePreview(
    string Mime, [property: JsonPropertyName("base64_data")] byte[] Data, long Size) : PreviewContent;
public sealed record BinaryPreview(long Size) : PreviewContent;

[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(CreateRequest), "create")]
[JsonDerivedType(typeof(ExtractRequest), "extract")]
[JsonDerivedType(typeof(TestRequest), "test")]
public abstract record JobRequest;
public sealed record CreateRequest(CreateOptions Options) : JobRequest;
public sealed record ExtractRequest(ExtractOptions Options) : JobRequest;
public sealed record TestRequest(TestOptions Options) : JobRequest;

public sealed record CreateOptions(
    IReadOnlyList<string> Inputs, string OutputPath, ArchiveFormat Format, CompressionLevel Level,
    string? Password, bool ExcludeJunk);

public sealed record ExtractOptions(
    string ArchivePath, ExtractTarget Target, string? Password, IReadOnlyList<string> SelectedEntries,
    bool SingleFile = false);

public sealed record TestOptions(string ArchivePath, string? Password);

public sealed record ExtractTarget(string Mode, string Path)
{
    /// <summary>Un seul élément est posé tel quel, plusieurs vont dans un dossier au nom de l'archive.</summary>
    public static ExtractTarget Smart(string folder) => new("smart", folder);
    /// <summary>Directement dans ce dossier.</summary>
    public static ExtractTarget Custom(string folder) => new("custom", folder);
}

public sealed record Reply<T>(T? Ok, EngineFailure? Error) where T : class;

/// <summary><c>Message</c> : détail technique, en anglais.</summary>
public sealed record EngineFailure(string Code, string Message)
{
    public static readonly EngineFailure Internal = new("other", "internal error");
    /// <summary>Le moteur a laissé l'élément de côté, ou c'est un lien dont la cible n'est pas avec lui.</summary>
    public static readonly EngineFailure NotExtracted = new("not_extracted", "the entry was skipped, or is a link");

    public bool NeedsPassword => Code is "password_required" or "invalid_password";

    public string Description => Code switch
    {
        "password_required" => "Cette archive est protégée par un mot de passe.",
        "invalid_password" => "Le mot de passe est incorrect.",
        "corrupt" => "L’archive est endommagée ou incomplète.",
        "unsupported" => "Ce format d’archive n’est pas pris en charge.",
        "unsafe_path" => "Cette archive essaie d’écrire en dehors du dossier choisi. Rien n’a été extrait.",
        "missing_volume" => $"Il manque une partie de l’archive : {MissingVolume}.",
        "disk_full" => "Il n’y a plus assez de place sur le disque.",
        "permission" => "Windows refuse l’accès à ce fichier ou à ce dossier.",
        "read_only" => "Ce disque est en lecture seule. Choisir un autre dossier de destination.",
        "not_found" => "Ce fichier est introuvable. Il a peut-être été déplacé ou supprimé.",
        "in_use" => "Un autre programme utilise ce fichier. Le fermer, puis réessayer.",
        "already_exists" => "Un élément du même nom existe déjà.",
        "not_extracted" => "C’est un raccourci vers un autre élément (un lien symbolique). Ouvrir directement cet élément dans l’archive.",
        "io" => "Une erreur de lecture ou d’écriture est survenue.",
        _ => "Une erreur inattendue est survenue.",
    };

    private string MissingVolume => System.IO.Path.GetFileName(Message[(Message.IndexOf(": ", StringComparison.Ordinal) is var i and >= 0 ? i + 2 : 0)..]);

    public EngineException ToException() => new(this);
}

public sealed class EngineException(EngineFailure failure) : Exception(failure.Description)
{
    public EngineFailure Failure { get; } = failure;
    public static EngineException Internal => new(EngineFailure.Internal);
}

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase, AllowOutOfOrderMetadataProperties = true)]
[JsonSerializable(typeof(Reply<ArchiveListing>), TypeInfoPropertyName = "ReplyArchiveListing")]
[JsonSerializable(typeof(Reply<PreviewContent>), TypeInfoPropertyName = "ReplyPreviewContent")]
[JsonSerializable(typeof(JobStatus))]
[JsonSerializable(typeof(IReadOnlyList<AppStyle>), TypeInfoPropertyName = "Styles")]
[JsonSerializable(typeof(JobRequest))]
internal sealed partial class EngineJson : JsonSerializerContext;
