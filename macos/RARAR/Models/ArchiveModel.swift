import Foundation
import Observation

/// L'archive ouverte dans la fenêtre : dossier affiché, recherche, tri et sélection.
@Observable
final class ArchiveModel: Identifiable {
    let url: URL
    let listing: ArchiveListing
    let tree: ArchiveTree
    /// Retenu seulement tant que l'archive est ouverte, jamais enregistré.
    var password: String?

    private(set) var folder = ""
    private(set) var rows: [ArchiveItem] = []
    var selection: Set<String> = []
    var search = "" { didSet { if search != oldValue { refresh() } } }
    var sortOrder = [KeyPathComparator(\ArchiveItem.name, comparator: .localizedStandard)] {
        didSet { refresh() }
    }

    init(url: URL, listing: ArchiveListing, tree: ArchiveTree, password: String?) {
        self.url = url
        self.listing = listing
        self.tree = tree
        self.password = password
        refresh()
    }

    var name: String { url.lastPathComponent }

    var summary: String {
        var parts = [listing.formatLabel, Phrase.files(Int64(listing.fileCount))]
        parts.append((listing.totalUncompressed ?? listing.archiveSize).asFileSize)
        if listing.hasEncryptedEntries { parts.append("chiffrée") }
        return parts.joined(separator: "  ·  ")
    }

    /// La recherche couvre le dossier affiché et ses sous-dossiers : le champ le dit.
    var searchPrompt: String { folder.isEmpty ? "Rechercher" : "Rechercher dans \((folder as NSString).lastPathComponent)" }

    var isSearching: Bool { !search.trimmingCharacters(in: .whitespaces).isEmpty }

    /// Dossiers traversés, de la racine au dossier affiché.
    var pathComponents: [(name: String, path: String)] {
        var result: [(String, String)] = [(name, "")]
        var path = ""
        for part in folder.split(separator: "/") {
            path = path.isEmpty ? String(part) : "\(path)/\(part)"
            result.append((String(part), path))
        }
        return result
    }

    func enter(_ folder: String) {
        search = ""
        self.folder = folder
        selection = []
        refresh()
    }

    /// Remonte d'un niveau, en gardant sélectionné le dossier que l'on quitte.
    func goUp() {
        guard !folder.isEmpty else { return }
        let left = folder
        enter((folder as NSString).deletingLastPathComponent)
        selection = [left]
    }

    func item(_ id: String?) -> ArchiveItem? {
        guard let id else { return nil }
        return rows.first { $0.id == id }
    }

    private func refresh() {
        let text = search.trimmingCharacters(in: .whitespaces)
        let items = text.isEmpty ? tree.contents(of: folder) : tree.search(text, in: folder)
        // Les dossiers restent groupés en tête, quel que soit le tri.
        rows = items.filter(\.isFolder).sorted(using: sortOrder) + items.filter { !$0.isFolder }.sorted(using: sortOrder)
        selection.formIntersection(rows.map(\.id))
    }
}
