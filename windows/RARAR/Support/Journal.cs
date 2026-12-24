namespace Rarar.Support;

/// <summary>Garde la dernière erreur imprévue à côté des réglages. Rien n'est envoyé.</summary>
internal static class Journal
{
    /// <summary>Lance une action sans l'attendre. Une erreur imprévue s'arrête ici au lieu de disparaître.</summary>
    public static async void Watch(Task task)
    {
        try { await task; }
        catch (Exception e) { Write(e); throw; }
    }

    public static void Write(Exception error)
    {
        try
        {
            Directory.CreateDirectory(Preferences.Folder);
            File.WriteAllText(Path.Combine(Preferences.Folder, "erreur.txt"), $"{DateTime.Now:s}\n{error}\n");
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }
}
