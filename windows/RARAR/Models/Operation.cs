using Rarar.Engine;
using Rarar.Support;

namespace Rarar.Models;

public enum OperationKind { Create, Extract, Test }

/// <summary>Une compression, une extraction ou une vérification, avec sa progression.</summary>
public sealed partial class Operation(OperationKind kind, string name) : Observable
{
    private EngineJob? job;
    private JobState state = JobState.Running;
    private JobProgress progress = new();

    public OperationKind Kind { get; } = kind;
    /// <summary>Nom de l'archive.</summary>
    public string Name { get; } = name;
    public JobSummary? Summary { get; private set; }
    public EngineFailure? Error { get; private set; }

    public JobState State
    {
        get => state;
        private set
        {
            if (Set(ref state, value))
                Raise(nameof(IsActive), nameof(IsPaused), nameof(IsDone), nameof(CanReveal), nameof(Title), nameof(Status), nameof(Glyph), nameof(PauseGlyph), nameof(PauseLabel));
        }
    }

    public JobProgress Progress
    {
        get => progress;
        private set { if (Set(ref progress, value)) Raise(nameof(Status), nameof(Fraction), nameof(Detail)); }
    }

    public bool IsActive => state is JobState.Running or JobState.Paused;
    public bool IsPaused => state == JobState.Paused;
    public bool IsDone => !IsActive;
    public bool CanReveal => state == JobState.Finished && Kind != OperationKind.Test;
    /// <summary>Entre 0 et 1, négatif si le total est inconnu.</summary>
    public double Fraction => progress.Percent / 100 ?? -1;
    public string Detail => Error?.Message ?? progress.CurrentFile;
    public string PauseGlyph => IsPaused ? "\uE768" : "\uE769";
    public string PauseLabel => IsPaused ? "Reprendre" : "Mettre en pause";

    public string Glyph => (state, Kind) switch
    {
        (JobState.Finished, _) => "\uE930",
        (JobState.Failed, _) => "\uE7BA",
        (_, OperationKind.Create) => "\uE73F",
        (_, OperationKind.Extract) => "\uE740",
        _ => "\uEA18",
    };

    public string Title => (Kind, state) switch
    {
        // Le nom retenu : l'archive est numérotée si le nom était déjà pris.
        (OperationKind.Create, JobState.Finished) => $"{Path.GetFileName(Summary?.OutputPath) ?? Name} est prête",
        (OperationKind.Extract, JobState.Finished) => $"{Name} est extraite",
        (OperationKind.Test, JobState.Finished) => $"{Name} est intacte",
        (OperationKind.Create, JobState.Failed) => $"Compression impossible : {Name}",
        (OperationKind.Extract, JobState.Failed) => $"Extraction impossible : {Name}",
        (OperationKind.Test, JobState.Failed) => $"{Name} a un problème",
        (OperationKind.Create, _) => $"Compression de {Name}",
        (OperationKind.Extract, _) => $"Extraction de {Name}",
        _ => $"Vérification de {Name}",
    };

    public string Status
    {
        get
        {
            if (Error is { } error) return error.Description;
            return Summary is { } s ? Phrase.Summary(s) : Phrase.Status(progress, IsPaused);
        }
    }

    /// <summary>Lance le travail et rend son résultat, <c>null</c> après une annulation.</summary>
    public async Task<JobSummary?> RunAsync(JobRequest request)
    {
        using var awake = Awake.Begin();
        try
        {
            using var running = job = new EngineJob(request);
            while (true)
            {
                var status = running.Poll();
                (Summary, Error) = (status.Summary, status.Error);
                Progress = status.Progress;
                State = status.State;
                if (!IsActive) break;
                await Task.Delay(100);
            }
        }
        catch (Exception e) when (e is not EngineException)
        {
            Error = new("other", e.Message);
            State = JobState.Failed;
        }
        finally { job = null; }
        return state == JobState.Failed ? throw (Error ?? EngineFailure.Internal).ToException() : Summary;
    }

    public void TogglePause()
    {
        if (job is null || !IsActive) return;
        var pause = state == JobState.Running;
        job.SetPaused(pause);
        State = pause ? JobState.Paused : JobState.Running;
    }

    public void Cancel() => job?.Cancel();
}
