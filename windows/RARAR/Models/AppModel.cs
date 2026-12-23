using System.Collections.ObjectModel;
using System.Diagnostics;
using Rarar.Engine;
using Rarar.Support;

namespace Rarar.Models;

/// <summary>Ce que la fenêtre fait pour le modèle : questions et choix de fichiers.</summary>
public interface IAppWindow
{
    Task<string?> AskPasswordAsync(string name, bool isRetry);
    Task ShowErrorAsync(string title, string message);
    Task<bool> ConfirmAsync(string title, string message, string action);
    Task<string?> PickArchiveAsync();
    Task<IReadOnlyList<string>> PickFilesAsync();
    Task<string?> PickFolderAsync(string prompt);
    void Attention();
}

public abstract record Screen;
public sealed record HomeScreen : Screen;
public sealed record OpeningScreen(string Path) : Screen;
public sealed record ArchiveScreen(ArchiveModel Model) : Screen;
public sealed record ComposeScreen(ComposeModel Model) : Screen;
public sealed record SettingsScreen : Screen;

/// <summary>État de l'app : écran affiché, travaux en cours, questions posées.</summary>
public sealed partial class AppModel(IAppWindow window, Preferences preferences) : Observable
{
    private Screen screen = new HomeScreen();
    private readonly SemaphoreSlim passwordQuestion = new(1);

    public Preferences Preferences { get; } = preferences;
    public ObservableCollection<Operation> Operations { get; } = [];
    public Screen Screen { get => screen; private set => Set(ref screen, value); }
    public bool HasActiveOperations => Operations.Any(o => o.IsActive);

    // ---- Ouvrir

    public async Task HandleAsync(LaunchRequest request)
    {
        var paths = request.Paths;
        switch (request.Action)
        {
            case LaunchAction.Open when paths.Count == 1: await OpenAsync(paths[0]); break;
            case LaunchAction.Extract: await Task.WhenAll(paths.Select(p => ExtractAsync(p))); break;
            case LaunchAction.ExtractTo when paths.Count > 0:
                if (await window.PickFolderAsync("Extraire") is { } folder) await Task.WhenAll(paths.Select(p => ExtractAsync(p, folder: folder)));
                break;
            case LaunchAction.Test: await Task.WhenAll(paths.Select(p => TestAsync(p))); break;
            case LaunchAction.Zip when paths.Count > 0: await CreateAsync(new(paths, ArchiveFormat.Zip, Preferences.Level), remember: false); break;
            case LaunchAction.SevenZ when paths.Count > 0: await CreateAsync(new(paths, ArchiveFormat.SevenZ, Preferences.Level), remember: false); break;
            case LaunchAction.Compress when paths.Count > 0: Compose(paths); break;
            case LaunchAction.Open or LaunchAction.Receive: await ReceiveAsync(paths, fromExplorer: true); break;
        }
    }

    /// <summary>Point d'entrée commun au glisser-déposer et à l'Explorateur.</summary>
    public async Task ReceiveAsync(IReadOnlyList<string> paths, bool fromExplorer = false)
    {
        if (paths.Count == 0) return;
        if (screen is ComposeScreen compose) compose.Model.Add(paths);
        else if (!paths.All(p => Archives.IsArchive(p) && !Directory.Exists(p))) Compose(paths);
        else if (paths.Count > 1 || (fromExplorer && Preferences.ExtractOnOpen)) await Task.WhenAll(paths.Select(p => ExtractAsync(p)));
        else await OpenAsync(paths[0]);
    }

    public async Task OpenAsync(string path)
    {
        var previous = screen is OpeningScreen or SettingsScreen ? new HomeScreen() : screen;
        var opening = new OpeningScreen(path);
        Screen = opening;
        string? password = null;
        while (true)
        {
            try
            {
                var listing = await RararEngine.ListAsync(path, password);
                var tree = await Task.Run(() => new ArchiveTree(listing.Entries));
                if (screen != opening) return;
                Screen = new ArchiveScreen(new(path, listing, tree, password));
                Preferences.AddRecent(path);
                return;
            }
            catch (EngineException e)
            {
                if (screen != opening) return;
                if (e.Failure.NeedsPassword)
                {
                    if (await AskPasswordAsync(path, password is not null) is { } answer) { password = answer; continue; }
                }
                else await window.ShowErrorAsync($"Impossible d’ouvrir « {Path.GetFileName(path)} »", e.Failure.Description);
                if (screen == opening) Screen = previous;
                return;
            }
        }
    }

    public void Compose(IReadOnlyList<string> paths) => Screen = new ComposeScreen(new(paths, Preferences.Format, Preferences.Level));
    public void GoHome() => Screen = new HomeScreen();
    public void ShowSettings() => Screen = new SettingsScreen();
    public void Show(Screen target) => Screen = target;

    public async Task ChooseArchiveAsync() { if (await window.PickArchiveAsync() is { } path) await OpenAsync(path); }

    public async Task ChooseFilesAsync() => AddOrCompose(await window.PickFilesAsync());
    public async Task ChooseFolderAsync() { if (await window.PickFolderAsync("Ajouter") is { } folder) AddOrCompose(new[] { folder }); }

    public Task<string?> PickDestinationAsync() => window.PickFolderAsync("Choisir");

    private void AddOrCompose(IReadOnlyList<string> paths)
    {
        if (paths.Count == 0) return;
        if (screen is ComposeScreen c) c.Model.Add(paths); else Compose(paths);
    }

    // ---- Travaux

    /// <summary>Extrait tout, ou seulement <paramref name="entries"/>. Sans dossier choisi : à côté de l'archive.</summary>
    public Task ExtractAsync(string path, IReadOnlyList<string>? entries = null, string? folder = null, ArchiveModel? model = null)
    {
        // Une sélection garde son arborescence, dans un dossier au nom de l'archive.
        var target = ExtractTarget.Smart(folder ?? Path.GetDirectoryName(path) ?? path);
        return StartAsync(OperationKind.Extract, path, model, p => new ExtractRequest(new(path, target, p, entries ?? Array.Empty<string>())));
    }

    public async Task ExtractChoosingFolderAsync(ArchiveModel model, IReadOnlyList<string>? entries = null)
    {
        if (await window.PickFolderAsync("Extraire") is { } folder) await ExtractAsync(model.Path, entries, folder, model);
    }

    public Task TestAsync(string path, ArchiveModel? model = null) =>
        StartAsync(OperationKind.Test, path, model, p => new TestRequest(new(path, p)));

    public Task CreateAsync(ComposeModel model, bool remember = true)
    {
        if (!model.IsReady) return Task.CompletedTask;
        if (remember)
        {
            (Preferences.Format, Preferences.Level) = (model.Format, model.Level);
            Preferences.Save();
            Screen = new HomeScreen();
        }
        var request = model.Request(Preferences.ExcludeJunk);
        return StartAsync(OperationKind.Create, request.Options.OutputPath, null, _ => request);
    }

    private async Task StartAsync(OperationKind kind, string path, ArchiveModel? model, Func<string?, JobRequest> request)
    {
        var password = model?.Password;
        while (true)
        {
            var operation = new Operation(kind, Path.GetFileName(path));
            Operations.Insert(0, operation);
            try
            {
                var summary = await operation.RunAsync(request(password));
                if (summary is null) { Operations.Remove(operation); return; }
                if (model is not null && password is not null) model.Password = password;
                window.Attention();
                if (kind == OperationKind.Create) Preferences.AddRecent(summary.OutputPath);
                if (operation.CanReveal && Preferences.RevealWhenDone) Reveal(operation);
                return;
            }
            catch (EngineException e) when (e.Failure.NeedsPassword)
            {
                Operations.Remove(operation);
                if (await AskPasswordAsync(path, e.Failure.Code == "invalid_password") is not { } answer) return;
                password = answer;
            }
            catch (EngineException) { window.Attention(); return; }
        }
    }

    public static void Reveal(Operation operation)
    {
        if (operation.Summary is not { } s) return;
        // Chemin entre guillemets : une virgule dans un nom couperait l'argument.
        using var _ = Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{s.OutputPath.Replace('/', '\\')}\""));
    }

    public void Dismiss(Operation operation)
    {
        operation.Cancel();
        Operations.Remove(operation);
    }

    /// <summary>Annule tout et attend que les fichiers incomplets soient effacés.</summary>
    public async Task CancelAllAsync()
    {
        var active = Operations.Where(o => o.IsActive).ToList();
        active.ForEach(o => o.Cancel());
        while (active.Any(o => o.IsActive)) await Task.Delay(20);
    }

    // ---- Mot de passe

    private async Task<string?> AskPasswordAsync(string path, bool isRetry)
    {
        // Une seule question à la fois.
        await passwordQuestion.WaitAsync();
        try { return await window.AskPasswordAsync(Path.GetFileName(path), isRetry); }
        finally { passwordQuestion.Release(); }
    }

    /// <summary>Demande le mot de passe d'une archive ouverte, et le vérifie.</summary>
    public async Task<bool> UnlockAsync(ArchiveModel model)
    {
        // Le plus petit fichier chiffré suffit pour vérifier le mot de passe.
        var probe = model.Tree.All.Where(i => i.Encrypted && !i.IsLink).MinBy(i => i.Size ?? long.MaxValue);
        if (probe is null) return false;
        var isRetry = false;
        while (await AskPasswordAsync(model.Path, isRetry) is { } password)
        {
            try
            {
                await RararEngine.PreviewAsync(model.Path, probe.Id, password);
                model.Password = password;
                return true;
            }
            catch (EngineException e) when (e.Failure.NeedsPassword) { isRetry = true; }
            catch (EngineException e)
            {
                await window.ShowErrorAsync($"Impossible de lire « {model.Name} »", e.Failure.Description);
                return false;
            }
        }
        return false;
    }

    // ---- Ouvrir un fichier de l'archive

    private static readonly HashSet<string> Programs = new(StringComparer.OrdinalIgnoreCase)
    {
        ".exe", ".com", ".scr", ".pif", ".bat", ".cmd", ".ps1", ".psm1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh", ".hta", ".msi", ".msp",
        ".msix", ".appx", ".msixbundle", ".appxbundle", ".lnk", ".url", ".reg", ".cpl", ".jar", ".scf", ".inf", ".application", ".appref-ms",
        ".gadget", ".msc", ".chm", ".iso", ".vhd", ".vhdx", ".img", ".settingcontent-ms", ".library-ms", ".search-ms", ".diagcab", ".appinstaller",
    };

    public async Task OpenItemAsync(ArchiveModel model, ArchiveItem item)
    {
        if (Programs.Contains(item.Extension))
        {
            await window.ShowErrorAsync("Extraire d’abord ce fichier", $"« {item.Name} » peut agir sur ce PC. RARAR ne le lance pas depuis une archive.");
            return;
        }
        if (item.Encrypted && model.Password is null && !await UnlockAsync(model)) return;
        try
        {
            var file = await ExtractedItems.ExtractAsync(item, model.Path, model.Password);
            using var _ = Process.Start(new ProcessStartInfo(file) { UseShellExecute = true });
        }
        catch (EngineException e) { await window.ShowErrorAsync($"Impossible d’ouvrir « {item.Name} »", e.Failure.Description); }
        catch (System.ComponentModel.Win32Exception) { await window.ShowErrorAsync($"Impossible d’ouvrir « {item.Name} »", "Aucune app de ce PC ne sait ouvrir ce fichier."); }
    }
}
