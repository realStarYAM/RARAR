using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;

namespace Rarar.Engine;

/// <summary>Fonctions de <c>rarar.h</c>.</summary>
internal static partial class Native
{
    private const string Library = "rarar_ffi";

    [LibraryImport(Library)] internal static partial nint rarar_version();
    [LibraryImport(Library)] internal static partial void rarar_string_free(nint text);
    [LibraryImport(Library)] internal static partial nint rarar_themes();
    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial nint rarar_list(string path, string? password);
    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial nint rarar_preview(string path, string entry, string? password);
    [LibraryImport(Library, StringMarshalling = StringMarshalling.Utf8)]
    internal static partial nint rarar_job_start(string request);
    [LibraryImport(Library)] internal static partial nint rarar_job_poll(nint job);
    [LibraryImport(Library)] internal static partial void rarar_job_set_paused(nint job, byte paused);
    [LibraryImport(Library)] internal static partial void rarar_job_cancel(nint job);
    [LibraryImport(Library)] internal static partial void rarar_job_free(nint job);
}

/// <summary>Accès au moteur Rust par son interface C.</summary>
public static class RararEngine
{
    public static string Version => Marshal.PtrToStringUTF8(Native.rarar_version()) ?? "";

    /// <summary>Les styles de l'app, dans l'ordre où les montrer.</summary>
    public static IReadOnlyList<AppStyle> Styles => styles ??= Decode(Native.rarar_themes(), EngineJson.Default.Styles);
    private static IReadOnlyList<AppStyle>? styles;

    /// <summary>Lit le contenu d'une archive, hors du thread de l'interface.</summary>
    public static Task<ArchiveListing> ListAsync(string path, string? password) =>
        Task.Run(() => Unwrap(Decode(Native.rarar_list(path, password), EngineJson.Default.ReplyArchiveListing)));

    /// <summary>Aperçu en mémoire d'un fichier de l'archive.</summary>
    public static Task<PreviewContent> PreviewAsync(string path, string entry, string? password) =>
        Task.Run(() => Unwrap(Decode(Native.rarar_preview(path, entry, password), EngineJson.Default.ReplyPreviewContent)));

    /// <summary>Lance un travail et attend sa fin.</summary>
    public static async Task<JobSummary> RunAsync(JobRequest request, CancellationToken cancel = default)
    {
        using var job = new EngineJob(request);
        while (true)
        {
            var status = job.Poll();
            switch (status.State)
            {
                case JobState.Finished: return status.Summary ?? throw EngineException.Internal;
                case JobState.Failed: throw (status.Error ?? EngineFailure.Internal).ToException();
                case JobState.Cancelled: throw new OperationCanceledException(cancel);
            }
            if (cancel.IsCancellationRequested) job.Cancel();
            await Task.Delay(30, CancellationToken.None);
        }
    }

    private static T Unwrap<T>(Reply<T> reply) where T : class =>
        reply.Ok ?? throw (reply.Error ?? EngineFailure.Internal).ToException();

    internal static T Decode<T>(nint json, JsonTypeInfo<T> type)
    {
        if (json == 0) throw EngineException.Internal;
        try
        {
            unsafe
            {
                return JsonSerializer.Deserialize(MemoryMarshal.CreateReadOnlySpanFromNullTerminated((byte*)json), type)
                    ?? throw EngineException.Internal;
            }
        }
        finally { Native.rarar_string_free(json); }
    }
}

/// <summary>Un travail en cours dans le moteur. Le moteur protège lui-même son état.</summary>
public sealed partial class EngineJob : IDisposable
{
    private nint handle;

    public EngineJob(JobRequest request)
    {
        handle = Native.rarar_job_start(JsonSerializer.Serialize(request, EngineJson.Default.JobRequest));
        if (handle == 0) throw EngineException.Internal;
    }

    public JobStatus Poll()
    {
        ObjectDisposedException.ThrowIf(handle == 0, this);
        return RararEngine.Decode(Native.rarar_job_poll(handle), EngineJson.Default.JobStatus);
    }

    public void SetPaused(bool paused) { if (handle != 0) Native.rarar_job_set_paused(handle, paused ? (byte)1 : (byte)0); }
    public void Cancel() { if (handle != 0) Native.rarar_job_cancel(handle); }

    public void Dispose()
    {
        // Attend la fin du travail et l'effacement de ses restes, donc jamais sur le thread de l'interface.
        var old = Interlocked.Exchange(ref handle, 0);
        if (old != 0) _ = Task.Run(() => Native.rarar_job_free(old));
    }
}
