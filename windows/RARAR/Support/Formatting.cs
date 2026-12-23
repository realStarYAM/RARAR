using System.Globalization;
using Rarar.Engine;

namespace Rarar.Support;

public static class Sizes
{
    /// <summary>« 4,2 Mo », avec les mêmes unités que l'Explorateur (1 Ko = 1024 octets).</summary>
    public static string AsFileSize(this long bytes)
    {
        string[] units = ["o", "Ko", "Mo", "Go", "To", "Po"];
        double value = bytes;
        var unit = 0;
        while (value >= 999.5 && unit < units.Length - 1) { value /= 1024; unit++; }
        var digits = unit == 0 || value >= 99.95 ? "N0" : value >= 9.995 ? "0.#" : "0.##";
        return $"{value.ToString(digits, CultureInfo.CurrentCulture)}\u00A0{units[unit]}";
    }
}

public static class Phrase
{
    /// <summary>« 1 fichier », « 4 384 fichiers ».</summary>
    public static string Count(long n, string singular, string plural) =>
        $"{n.ToString("N0", CultureInfo.CurrentCulture)} {(n < 2 ? singular : plural)}";

    public static string Files(long n) => Count(n, "fichier", "fichiers");

    /// <summary>Durée courte : « 8 s », « 3 min 20 s », « 1 h 05 min ».</summary>
    public static string Duration(long milliseconds)
    {
        var s = Math.Max(1, (milliseconds + 999) / 1000);
        if (s < 60) return $"{s} s";
        if (s < 3600) return s % 60 == 0 ? $"{s / 60} min" : $"{s / 60} min {s % 60} s";
        return $"{s / 3600} h {s % 3600 / 60:00} min";
    }

    /// <summary>Ligne d'état d'un travail en cours : « 42 %, 312 Mo/s, reste 12 s ».</summary>
    public static string Status(JobProgress p, bool paused)
    {
        List<string> parts = [];
        if (p.Percent is { } percent) parts.Add($"{(int)percent} %");
        if (paused) parts.Add("en pause");
        else
        {
            if (p.Speed > 0) parts.Add($"{((long)p.Speed).AsFileSize()}/s");
            if (p.EtaMs is > 0 and { } eta) parts.Add($"reste {Duration(eta)}");
        }
        return parts.Count == 0 ? "Préparation…" : string.Join("  ·  ", parts);
    }

    public static string Summary(JobSummary s)
    {
        List<string> parts = [Files(s.FilesProcessed)];
        if (s.ArchiveSize is { } size)
        {
            var saved = s.BytesProcessed > size ? (int)(100 - (double)size / s.BytesProcessed * 100) : 0;
            parts.Add(saved > 0 ? $"{size.AsFileSize()}, soit {saved} % de moins" : size.AsFileSize());
        }
        else parts.Add(s.BytesProcessed.AsFileSize());
        parts.Add($"en {Duration(s.ElapsedMs)}");
        if (s.Skipped > 0) parts.Add(Count(s.Skipped, "élément ignoré", "éléments ignorés"));
        return string.Join("  ·  ", parts);
    }
}
