import Foundation
import Observation

/// Une archive en préparation : son contenu et ses réglages.
@Observable
final class ComposeModel {
    struct Input: Identifiable, Hashable {
        let url: URL
        var size: Int64?
        var id: URL { url }
    }

    private(set) var inputs: [Input] = []
    var name = ""
    var folder: URL
    var format = Preferences.defaultFormat
    var level = Preferences.defaultLevel
    var encrypts = false
    var password = ""
    var confirmation = ""

    init(_ urls: [URL]) {
        folder = urls.first?.deletingLastPathComponent() ?? .downloadsDirectory
        add(urls)
        // Un seul élément donne son nom à l'archive, comme dans le Finder.
        if let first = urls.first {
            let single = first.isDirectory ? first.lastPathComponent : first.deletingPathExtension().lastPathComponent
            name = urls.count == 1 ? single : "Archive"
        } else {
            name = "Archive"
        }
    }

    var totalSize: Int64? {
        inputs.reduce(Int64?(0)) { sum, i in sum.flatMap { s in i.size.map { s + $0 } } }
    }

    var outputURL: URL {
        folder.appending(path: "\(cleanName).\(format.rawValue)", directoryHint: .notDirectory)
    }

    private var cleanName: String {
        var n = name.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "/", with: "-")
        // Ne pas doubler une extension déjà tapée.
        if n.lowercased().hasSuffix(".\(format.rawValue)") { n.removeLast(format.rawValue.count + 1) }
        return n
    }

    /// Ce qui empêche de lancer la compression, `nil` si tout est prêt.
    var problem: String? {
        if inputs.isEmpty { return "Ajouter au moins un fichier." }
        if cleanName.isEmpty || cleanName.hasPrefix(".") { return "Donner un nom à l’archive." }
        if encrypts {
            if password.isEmpty { return "Choisir un mot de passe." }
            if password != confirmation { return "Les deux mots de passe sont différents." }
        }
        return nil
    }

    func add(_ urls: [URL]) {
        let known = Set(inputs.map(\.url.standardizedFileURL))
        let new = urls.map(\.standardizedFileURL).filter { !known.contains($0) }
        inputs += new.map { Input(url: $0) }
        for url in new {
            Task {
                let size = await Self.measure(url)
                if let i = inputs.firstIndex(where: { $0.url == url }) { inputs[i].size = size }
            }
        }
    }

    func remove(_ ids: Set<URL>) { inputs.removeAll { ids.contains($0.url) } }

    func request() -> JobRequest {
        .create(.init(inputs: inputs.map(\.url.path), outputPath: outputURL.unique.path, format: format, level: level,
                      password: encrypts ? password : nil,
                      excludeJunk: UserDefaults.standard.bool(forKey: Preferences.excludeJunk)))
    }

    @concurrent
    nonisolated private static func measure(_ url: URL) async -> Int64 {
        let keys: Set<URLResourceKey> = [.isRegularFileKey, .fileSizeKey]
        func size(_ url: URL) -> Int64 {
            guard let v = try? url.resourceValues(forKeys: keys), v.isRegularFile == true else { return 0 }
            return Int64(v.fileSize ?? 0)
        }
        guard url.isDirectory else { return size(url) }
        var total: Int64 = 0
        let files = FileManager.default.enumerator(at: url, includingPropertiesForKeys: Array(keys))
        while let file = files?.nextObject() as? URL { total += size(file) }
        return total
    }
}
