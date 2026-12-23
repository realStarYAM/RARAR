import Foundation

/// Réglages, enregistrés par le système.
nonisolated enum Preferences {
    static let revealWhenDone = "revealWhenDone"
    static let excludeJunk = "excludeJunk"
    static let extractOnOpen = "extractOnOpen"
    static let showPreview = "showPreview"
    static let format = "format"
    static let level = "level"

    static func registerDefaults() {
        UserDefaults.standard.register(defaults: [
            revealWhenDone: true,
            excludeJunk: true,
            extractOnOpen: false,
            showPreview: true,
            format: ArchiveFormat.zip.rawValue,
            level: CompressionLevel.normal.rawValue,
        ])
    }

    static var defaultFormat: ArchiveFormat { value(format) ?? .zip }
    static var defaultLevel: CompressionLevel { value(level) ?? .normal }

    private static func value<T: RawRepresentable<String>>(_ key: String) -> T? {
        UserDefaults.standard.string(forKey: key).flatMap(T.init(rawValue:))
    }
}
