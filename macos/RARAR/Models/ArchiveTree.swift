import Foundation
import UniformTypeIdentifiers

/// Un fichier ou un dossier de l'archive, tel qu'affiché.
nonisolated struct ArchiveItem: Identifiable, Hashable, Sendable {
    /// Chemin complet dans l'archive.
    let id: String
    var name: String
    var isFolder: Bool
    var isLink = false
    var size: Int64?
    var packedSize: Int64?
    var modified: Date?
    var encrypted = false

    var fileExtension: String { isFolder ? "" : (name as NSString).pathExtension.lowercased() }
    var parent: String { (id as NSString).deletingLastPathComponent }
    // Valeurs de tri : une taille ou une date inconnue passe avant toutes les autres.
    var sortSize: Int64 { size ?? -1 }
    var sortPackedSize: Int64 { packedSize ?? -1 }
    var sortDate: Date { modified ?? .distantPast }

    fileprivate mutating func addPacked(_ bytes: Int64) { packedSize = (packedSize ?? 0) + bytes }

    var contentType: UTType {
        if isFolder { return .folder }
        if isLink { return .symbolicLink }
        return UTType(filenameExtension: fileExtension) ?? .data
    }
}

/// Arborescence reconstruite à partir de la liste à plat du moteur.
nonisolated struct ArchiveTree: Sendable {
    private(set) var children: [String: [ArchiveItem]] = ["": []]
    private(set) var all: [ArchiveItem] = []

    init(_ entries: [ArchiveEntry]) {
        var items: [String: ArchiveItem] = [:]
        items.reserveCapacity(entries.count)
        var order: [String] = []

        /// Beaucoup d'archives ne déclarent pas leurs dossiers : on les déduit des chemins.
        func addFolder(_ path: String) {
            guard !path.isEmpty, items[path] == nil else { return }
            let name = (path as NSString).lastPathComponent
            items[path] = ArchiveItem(id: path, name: name, isFolder: true, size: 0)
            order.append(path)
            addFolder((path as NSString).deletingLastPathComponent)
        }

        for e in entries {
            let date = e.modified.map(Date.init(timeIntervalSince1970:))
            if e.isDir {
                addFolder(e.path)
                items[e.path]?.modified = date
                continue
            }
            let ns = e.path as NSString
            let isNew = items.updateValue(
                ArchiveItem(id: e.path, name: ns.lastPathComponent, isFolder: false, isLink: e.isLink,
                            size: e.size, packedSize: e.compressedSize, modified: date, encrypted: e.encrypted),
                forKey: e.path) == nil
            guard isNew else { continue }
            order.append(e.path)
            var parent = ns.deletingLastPathComponent
            addFolder(parent)
            while !parent.isEmpty {
                items[parent]?.size? += e.size ?? 0
                if let packed = e.compressedSize { items[parent]?.addPacked(packed) }
                parent = (parent as NSString).deletingLastPathComponent
            }
        }
        all = order.compactMap { items[$0] }
        children = Dictionary(grouping: all, by: \.parent)
    }

    func contents(of folder: String) -> [ArchiveItem] { children[folder] ?? [] }

    func search(_ text: String, in folder: String) -> [ArchiveItem] {
        let prefix = folder.isEmpty ? "" : folder + "/"
        return all.filter { $0.id.hasPrefix(prefix) && $0.name.localizedStandardContains(text) }
    }
}
