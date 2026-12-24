using System.Diagnostics;
using System.Formats.Tar;
using System.Globalization;
using Microsoft.VisualStudio.TestTools.UnitTesting;
using Rarar.Engine;
using Rarar.Models;
using Rarar.Support;

[assembly: DoNotParallelize]

namespace Rarar.Tests;

/// <summary>Répond à la place de l'utilisateur.</summary>
internal sealed class FakeWindow : IAppWindow
{
    public Queue<string?> Passwords { get; } = new();
    public List<bool> Asked { get; } = [];
    public List<string> Errors { get; } = [];
    public Task<string?> AskPasswordAsync(string name, bool isRetry) { Asked.Add(isRetry); return Task.FromResult(Passwords.Count > 0 ? Passwords.Dequeue() : null); }
    public Task ShowErrorAsync(string title, string message) { Errors.Add(title); return Task.CompletedTask; }
    public Task<bool> ConfirmAsync(string title, string message, string action) => Task.FromResult(true);
    public Task<string?> PickArchiveAsync() => Task.FromResult<string?>(null);
    public Task<IReadOnlyList<string>> PickFilesAsync() => Task.FromResult<IReadOnlyList<string>>([]);
    public Task<string?> PickFolderAsync(string prompt) => Task.FromResult<string?>(null);
    public void Attention() { }
}

[TestClass]
public sealed class Tests
{
    private string folder = "";

    [TestInitialize]
    public void Start()
    {
        CultureInfo.CurrentCulture = new("fr-FR");
        folder = Directory.CreateTempSubdirectory("rarar-tests-").FullName;
    }

    [TestCleanup]
    public void Clean() => Directory.Delete(folder, true);

    private string File_(string name, string text)
    {
        var path = Path.Combine(folder, name);
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, text);
        return path;
    }

    private static ArchiveEntry Entry(string path, long? size = 1, bool dir = false, long? modified = null) =>
        new(path, dir, false, size, size, modified, false);

    private static ArchiveModel Model(params ArchiveEntry[] entries) =>
        new(@"C:\a\x.zip", new ArchiveListing(ArchiveFormat.Zip, "ZIP", 10, 20, entries.Length, 0, false, false, entries), new(entries), null);

    private async Task<string> CreateAsync(string name, string? password, params string[] inputs)
    {
        var format = name.EndsWith(".7z", StringComparison.Ordinal) ? ArchiveFormat.SevenZ : ArchiveFormat.Zip;
        var summary = await RararEngine.RunAsync(new CreateRequest(new(inputs, Path.Combine(folder, name), format, CompressionLevel.Fast, password, true)));
        return summary.OutputPath;
    }

    // ---- Arborescence

    [TestMethod]
    public void MissingFoldersAreRebuilt()
    {
        var tree = new ArchiveTree([Entry("a/b/c.txt", 5), Entry("a/d.txt", 7), Entry("a", null, true, 1_700_000_000)]);
        var a = tree.ContentsOf("").Single();
        Assert.IsTrue(a.IsFolder);
        Assert.AreEqual(12, a.Size);
        Assert.IsNotNull(a.Modified);
        Assert.HasCount(2, tree.ContentsOf("a"));
    }

    [TestMethod]
    public void SearchIgnoresCaseAndAccents()
    {
        var model = Model(Entry("été/Résumé.txt"), Entry("autre.txt"));
        model.Search = "resume";
        Assert.AreEqual("Résumé.txt", model.Rows.Single().Name);
        Assert.AreEqual("été", model.Rows.Single().Location);
    }

    [TestMethod]
    public void NavigationAndSorting()
    {
        var model = Model(Entry("page 10.txt", 1), Entry("page 2.txt", 9), Entry("dossier/x.txt", 3));
        CollectionAssert.AreEqual(new[] { "dossier", "page 2.txt", "page 10.txt" }, model.Rows.Select(r => r.Name).ToArray());
        model.SortBy(SortColumn.Size);
        CollectionAssert.AreEqual(new[] { "dossier", "page 10.txt", "page 2.txt" }, model.Rows.Select(r => r.Name).ToArray());
        model.Enter("dossier");
        Assert.AreEqual("x.txt", model.Rows.Single().Name);
        CollectionAssert.AreEqual(new[] { "x.zip", "dossier" }, model.PathParts.Select(p => p.Name).ToArray());
    }

    [TestMethod]
    public void LargeArchivesStayFast()
    {
        var entries = Enumerable.Range(0, 100_000).Select(i => Entry($"d{i % 300}/s{i % 7}/f{i}.txt")).ToArray();
        var watch = Stopwatch.StartNew();
        var model = Model(entries);
        model.Search = "f9999";
        Assert.IsLessThan(3000, watch.ElapsedMilliseconds);
        Assert.IsNotEmpty(model.Rows);
    }

    // ---- Textes et réglages

    [TestMethod]
    public void Texts()
    {
        Assert.AreEqual("0\u00A0o", 0L.AsFileSize());
        Assert.AreEqual("1,5\u00A0Ko", 1536L.AsFileSize());
        Assert.AreEqual("1\u00A0Mo", (1L << 20).AsFileSize());
        Assert.AreEqual("1 fichier", Phrase.Files(1));
        Assert.AreEqual("1 s", Phrase.Duration(10));
        Assert.AreEqual("3 min 20 s", Phrase.Duration(200_000));
        Assert.AreEqual("1 h 05 min", Phrase.Duration(3_900_000));
    }

    [TestMethod]
    public void CommandLine()
    {
        var list = Path.Combine(folder, "rarar-1-2.liste");
        File.WriteAllLines(list, [@"C:\é à\a.zip", @"C:\b.rar"]);
        var request = LaunchRequest.Parse(["--extraire", "--liste", list]);
        Assert.AreEqual(LaunchAction.Extract, request.Action);
        CollectionAssert.AreEqual(new[] { @"C:\é à\a.zip", @"C:\b.rar" }, request.Paths.ToArray());
        Assert.IsFalse(File.Exists(list), "La liste temporaire doit disparaître");
        CollectionAssert.AreEqual(request.Paths.ToArray(), LaunchRequest.Decode(request.Encode()).Paths.ToArray());
        Assert.AreEqual(LaunchAction.Receive, LaunchRequest.Parse([@"C:\a.zip"]).Action);
        Assert.AreEqual(LaunchAction.None, LaunchRequest.Parse([]).Action);
        // Un fichier que RARAR n'a pas créé n'est jamais effacé.
        var mine = File_("à moi.txt", @"C:\a.zip");
        LaunchRequest.Parse(["--extraire", "--liste", mine]);
        Assert.IsTrue(File.Exists(mine));
    }

    [TestMethod]
    public void ArchiveDetection()
    {
        foreach (var yes in new[] { "a.ZIP", "a.tar.gz", "film.r00", "a.7z" }) Assert.IsTrue(Archives.IsArchive(yes), yes);
        foreach (var no in new[] { "a.txt", "a.rtf", "zip", "a.r0x" }) Assert.IsFalse(Archives.IsArchive(no), no);
    }

    [TestMethod]
    public void OutputNamesAndProblems()
    {
        var file = File_("Mon rapport.txt", "x");
        var model = new ComposeModel([file], ArchiveFormat.Zip, CompressionLevel.Normal);
        Assert.AreEqual("Mon rapport", model.Name);
        model.Name = "déjà.zip";
        Assert.AreEqual(Path.Combine(folder, "déjà.zip"), model.Request(true).Options.OutputPath);
        model.Name = "a:b";
        Assert.IsFalse(model.IsReady);
        model.Name = "ok";
        model.Encrypts = true;
        model.Password = "a";
        Assert.IsFalse(model.IsReady);
        model.Confirmation = "a";
        Assert.IsTrue(model.IsReady);
        model.Add([file.ToUpperInvariant()]);
        Assert.HasCount(1, model.Inputs);
    }

    [TestMethod]
    public void PreferencesSurviveDamage()
    {
        var file = Path.Combine(folder, "r", "reglages.json");
        new Preferences { Theme = AppTheme.Dark, Material = Material.Acrylic }.Save(file);
        Assert.AreEqual(AppTheme.Dark, Preferences.Load(file).Theme);
        File.WriteAllText(file, "{abîmé");
        Assert.AreEqual(AppTheme.System, Preferences.Load(file).Theme);
    }

    // ---- Moteur

    [TestMethod]
    public async Task PauseAndCancelLeaveNothing()
    {
        var big = Path.Combine(folder, "gros.bin");
        var bytes = new byte[96 << 20];
        new Random(1).NextBytes(bytes);
        File.WriteAllBytes(big, bytes);
        var output = Directory.CreateDirectory(Path.Combine(folder, "sortie")).FullName;
        using var job = new EngineJob(new CreateRequest(new([big], Path.Combine(output, "a.7z"), ArchiveFormat.SevenZ, CompressionLevel.Maximum, null, true)));
        job.SetPaused(true);
        await Task.Delay(400);
        var before = job.Poll().Progress.BytesDone;
        await Task.Delay(400);
        Assert.AreEqual(JobState.Paused, job.Poll().State);
        Assert.AreEqual(before, job.Poll().Progress.BytesDone);
        job.Cancel();
        while (job.Poll().State is JobState.Running or JobState.Paused) await Task.Delay(20);
        Assert.AreEqual(JobState.Cancelled, job.Poll().State);
        Assert.IsEmpty(Directory.GetFileSystemEntries(output));
    }

    [TestMethod]
    public async Task OpensLockedArchiveAfterAWrongPassword()
    {
        var archive = await CreateAsync("privé.7z", "bon", File_("a.txt", "bonjour"));
        var window = new FakeWindow();
        window.Passwords.Enqueue("faux");
        window.Passwords.Enqueue("bon");
        var app = new AppModel(window, new Preferences());
        await app.OpenAsync(archive);
        Assert.IsInstanceOfType<ArchiveScreen>(app.Screen);
        CollectionAssert.AreEqual(new[] { false, true }, window.Asked);
        await app.OpenAsync(archive);   // Annulé : l'écran précédent revient.
        Assert.IsInstanceOfType<ArchiveScreen>(app.Screen);
    }

    [TestMethod]
    public async Task DraggedItemsAreExtracted()
    {
        File_("Projet/été/note.txt", "bonjour");
        var archive = await CreateAsync("p.zip", null, Path.Combine(folder, "Projet"));
        var listing = await RararEngine.ListAsync(archive, null);
        var tree = new ArchiveTree(listing.Entries);
        var file = await ExtractedItems.ExtractAsync(tree.All.Single(i => i.Name == "note.txt"), archive, null);
        Assert.AreEqual("bonjour", File.ReadAllText(file));
        var dir = await ExtractedItems.ExtractAsync(tree.All.Single(i => i.Name == "été"), archive, null);
        Assert.IsTrue(File.Exists(Path.Combine(dir, "note.txt")));
        ExtractedItems.RemoveMine();
        Assert.IsFalse(File.Exists(file));
    }

    /// <summary>Sans droit de créer des liens, le moteur n'extrait rien : l'app s'arrêtait brutalement.</summary>
    [TestMethod]
    [DataRow("lien.txt", "cible.txt")]
    [DataRow("dossier/lien.txt", "../cible.txt")]
    [DataRow("fuite.txt", "../../ailleurs.txt")]
    public async Task OpeningALinkExplainsInsteadOfCrashing(string name, string target)
    {
        var archive = Path.Combine(folder, "liens.tar");
        using (var tar = new TarWriter(File.Create(archive)))
        {
            tar.WriteEntry(new PaxTarEntry(TarEntryType.RegularFile, "cible.txt") { DataStream = new MemoryStream("bonjour"u8.ToArray()) });
            tar.WriteEntry(new PaxTarEntry(TarEntryType.SymbolicLink, name) { LinkName = target });
        }
        var listing = await RararEngine.ListAsync(archive, null);
        var tree = new ArchiveTree(listing.Entries);
        var link = tree.All.Single(i => i.Id == name);
        Assert.IsTrue(link.IsLink);
        var failure = await Assert.ThrowsExactlyAsync<EngineException>(() => ExtractedItems.ExtractAsync(link, archive, null));
        Assert.AreEqual(EngineFailure.NotExtracted, failure.Failure);
        var window = new FakeWindow();
        await new AppModel(window, new Preferences()).OpenItemAsync(new(archive, listing, tree, null), link);
        Assert.HasCount(1, window.Errors);
        ExtractedItems.RemoveMine();
    }

    [TestMethod]
    public async Task ProgramsAreNeverLaunchedFromAnArchive()
    {
        var archive = await CreateAsync("p.zip", null, File_("outil.exe", "x"));
        var listing = await RararEngine.ListAsync(archive, null);
        var tree = new ArchiveTree(listing.Entries);
        var window = new FakeWindow();
        await new AppModel(window, new Preferences()).OpenItemAsync(new(archive, listing, tree, null), tree.All.Single());
        Assert.HasCount(1, window.Errors);
    }

    [TestMethod]
    public void StylesAreListedAndKept()
    {
        Assert.HasCount(25, RararEngine.Styles);
        Assert.AreEqual(StyleControls.Bevel, RararEngine.Styles.Single(s => s.Id == "windows-95").Controls);
        // Un réglage écrit avant les styles garde l'apparence de Windows.
        var old = System.Text.Json.JsonSerializer.Deserialize("""{"Theme":"Dark"}""", PreferencesJson.Default.Preferences)!;
        Assert.IsNull(old.Style);
        Assert.IsTrue(old.Effects);
        old.Style = "kabyle";
        var text = System.Text.Json.JsonSerializer.Serialize(old, PreferencesJson.Default.Preferences);
        Assert.AreEqual("kabyle", System.Text.Json.JsonSerializer.Deserialize(text, PreferencesJson.Default.Preferences)!.Style);
    }

    [TestMethod]
    public async Task ErrorsAreTranslated()
    {
        var damaged = File_("abîmée.zip", "ceci n'est pas une archive");
        var window = new FakeWindow();
        var app = new AppModel(window, new Preferences());
        await app.OpenAsync(damaged);
        Assert.HasCount(1, window.Errors);
        Assert.IsInstanceOfType<HomeScreen>(app.Screen);
        foreach (var code in new[] { "in_use", "invalid_password", "corrupt" })
            Assert.AreNotEqual("texte anglais", new EngineFailure(code, "texte anglais").Description, code);
    }
}
