import Foundation

nonisolated extension Int64 {
    /// « 4,2 Mo », avec les mêmes unités que le Finder.
    var asFileSize: String { formatted(.byteCount(style: .file)) }
}

nonisolated enum Phrase {
    /// « 1 fichier », « 4 384 fichiers ».
    static func count(_ n: Int64, _ singular: String, _ plural: String) -> String {
        "\(n.formatted()) \(n < 2 ? singular : plural)"
    }

    static func files(_ n: Int64) -> String { count(n, "fichier", "fichiers") }

    /// Durée courte : « 8 s », « 3 min 20 s », « 1 h 05 min ».
    static func duration(milliseconds: Int64) -> String {
        let s = max(1, (milliseconds + 999) / 1000)
        if s < 60 { return "\(s) s" }
        if s < 3600 { return s % 60 == 0 ? "\(s / 60) min" : "\(s / 60) min \(s % 60) s" }
        let minutes = (s % 3600) / 60
        return "\(s / 3600) h \(minutes < 10 ? "0" : "")\(minutes) min"
    }

    /// Ligne d'état d'un travail en cours : « 42 %, 312 Mo/s, reste 12 s ».
    static func status(_ p: JobProgress, paused: Bool) -> String {
        var parts: [String] = []
        if let percent = p.percent { parts.append("\(Int(percent)) %") }
        if paused {
            parts.append("en pause")
        } else {
            if p.speed > 0 { parts.append("\(Int64(p.speed).asFileSize)/s") }
            if let eta = p.etaMs, eta > 0 { parts.append("reste \(duration(milliseconds: eta))") }
        }
        return parts.isEmpty ? "Préparation…" : parts.joined(separator: "  ·  ")
    }
}

nonisolated extension URL {
    /// Extensions reconnues par le moteur (`detect.rs`).
    static let archiveExtensions: Set<String> = ["rar", "zip", "7z", "tar", "gz", "tgz", "zst", "zstd", "tzst"]

    var isArchive: Bool {
        // Les autres volumes d'un RAR découpé : film.r00, film.r01…
        let ext = pathExtension.lowercased()
        return Self.archiveExtensions.contains(ext) || ext.wholeMatch(of: /r\d\d/) != nil
    }

    var isDirectory: Bool { (try? resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false }

    /// Le même nom suivi de 2, 3… si l'élément existe déjà.
    var unique: URL {
        guard FileManager.default.fileExists(atPath: path) else { return self }
        let folder = deletingLastPathComponent(), ext = pathExtension
        let stem = deletingPathExtension().lastPathComponent
        return (2...).lazy
            .map { folder.appending(path: ext.isEmpty ? "\(stem) \($0)" : "\(stem) \($0).\(ext)") }
            .first { !FileManager.default.fileExists(atPath: $0.path) }!
    }
}
