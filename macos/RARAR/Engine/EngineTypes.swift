import Foundation

// Types échangés en JSON avec le moteur Rust. Les noms suivent `rarar-core/src/model.rs`.

nonisolated enum ArchiveFormat: String, Codable, Sendable {
    case zip, sevenZ = "7z", rar, tar, tarGz = "tar_gz", tarZst = "tar_zst", gz, zst
}

nonisolated enum CompressionLevel: String, Codable, Sendable, CaseIterable, Identifiable {
    case store, fast, normal, maximum

    var id: Self { self }

    var label: String {
        switch self {
        case .store: "Aucune"
        case .fast: "Rapide"
        case .normal: "Équilibrée"
        case .maximum: "Maximale"
        }
    }
}

nonisolated struct ArchiveEntry: Decodable, Sendable {
    var path: String
    var isDir: Bool
    var isLink: Bool
    var size: Int64?
    var compressedSize: Int64?
    var modified: Double?
    var encrypted: Bool
}

nonisolated struct ArchiveListing: Decodable, Sendable {
    var format: ArchiveFormat
    var formatLabel: String
    var archiveSize: Int64
    var totalUncompressed: Int64?
    var fileCount: Int
    var folderCount: Int
    var hasEncryptedEntries: Bool
    var solid: Bool
    var entries: [ArchiveEntry]
}

nonisolated struct JobProgress: Decodable, Sendable, Equatable {
    var currentFile = ""
    var filesDone: Int64 = 0
    var filesTotal: Int64 = 0
    var bytesDone: Int64 = 0
    var elapsedMs: Int64 = 0
    var etaMs: Int64?
    var speed: Double = 0
    var percent: Double?
}

nonisolated struct JobSummary: Decodable, Sendable, Equatable {
    var outputPath: String
    var filesProcessed: Int64
    var bytesProcessed: Int64
    var archiveSize: Int64?
    var skipped: Int64
    var elapsedMs: Int64
}

nonisolated struct JobStatus: Decodable, Sendable {
    enum State: String, Decodable, Sendable { case running, paused, finished, failed, cancelled }

    var state: State
    var progress: JobProgress
    var summary: JobSummary?
    var error: EngineError?
}

nonisolated enum JobRequest: Encodable, Sendable {
    struct Create: Encodable, Sendable {
        var inputs: [String]
        var outputPath: String
        var format: ArchiveFormat
        var level: CompressionLevel
        var password: String?
        var excludeJunk: Bool
    }

    struct Extract: Encodable, Sendable {
        var archivePath: String
        var target: ExtractTarget
        var password: String?
        var selectedEntries: [String] = []
        var singleFile = false
    }

    struct Test: Encodable, Sendable {
        var archivePath: String
        var password: String?
    }

    case create(Create), extract(Extract), test(Test)

    private enum Key: CodingKey { case kind, options }

    func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: Key.self)
        switch self {
        case .create(let o): try c.encode("create", forKey: .kind); try c.encode(o, forKey: .options)
        case .extract(let o): try c.encode("extract", forKey: .kind); try c.encode(o, forKey: .options)
        case .test(let o): try c.encode("test", forKey: .kind); try c.encode(o, forKey: .options)
        }
    }
}

nonisolated enum ExtractTarget: Encodable, Sendable, Equatable {
    /// Un seul élément est posé tel quel, plusieurs vont dans un dossier au nom de l'archive.
    case smart(URL)
    /// Directement dans ce dossier.
    case custom(URL)

    private enum Key: CodingKey { case mode, path }

    func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: Key.self)
        switch self {
        case .smart(let url): try c.encode("smart", forKey: .mode); try c.encode(url.path, forKey: .path)
        case .custom(let url): try c.encode("custom", forKey: .mode); try c.encode(url.path, forKey: .path)
        }
    }
}

nonisolated struct EngineError: Error, Decodable, Sendable, Equatable, LocalizedError {
    var code: String
    /// Détail technique, en anglais.
    var message: String

    var needsPassword: Bool { code == "password_required" || code == "invalid_password" }

    var errorDescription: String? {
        switch code {
        case "password_required": "Cette archive est protégée par un mot de passe."
        case "invalid_password": "Le mot de passe est incorrect."
        case "corrupt": "L’archive est endommagée ou incomplète."
        case "unsupported": "Ce format d’archive n’est pas pris en charge."
        case "unsafe_path": "Cette archive essaie d’écrire en dehors du dossier choisi. Rien n’a été extrait."
        case "missing_volume": "Il manque une partie de l’archive : \(Self.detail(message))."
        case "disk_full": "Il n’y a plus assez de place sur le disque."
        case "permission": "RARAR n’a pas le droit d’accéder à ce fichier ou à ce dossier."
        case "read_only": "Ce disque est en lecture seule. Choisir un autre dossier de destination."
        case "not_found": "Ce fichier est introuvable. Il a peut-être été déplacé ou supprimé."
        case "already_exists": "Un élément du même nom existe déjà."
        case "io": "Une erreur de lecture ou d’écriture est survenue."
        default: "Une erreur inattendue est survenue."
        }
    }

    private static func detail(_ message: String) -> String {
        message.split(separator: ": ", maxSplits: 1).last.map { String($0.split(separator: "/").last ?? $0) } ?? message
    }
}
