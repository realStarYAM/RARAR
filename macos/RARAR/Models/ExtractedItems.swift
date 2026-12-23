import Foundation

/// Extrait des éléments isolés dans un dossier temporaire, pour l'aperçu et le glisser-déposer.
/// Le dossier est vidé au lancement et à la fermeture de l'app.
nonisolated enum ExtractedItems {
    static let folder = FileManager.default.temporaryDirectory.appending(path: "RARAR", directoryHint: .isDirectory)

    static func removeAll() { try? FileManager.default.removeItem(at: folder) }

    /// Rend l'emplacement de l'élément extrait.
    static func extract(_ item: ArchiveItem, from archive: URL, password: String?) async throws -> URL {
        let target = folder.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: target, withIntermediateDirectories: true)
        do {
            _ = try await Engine.run(.extract(.init(
                archivePath: archive.path, target: .custom(target), password: password,
                selectedEntries: [item.id], singleFile: !item.isFolder)))
        } catch {
            try? FileManager.default.removeItem(at: target)
            throw error
        }
        return target.appending(path: item.id, directoryHint: item.isFolder ? .isDirectory : .notDirectory)
    }
}

/// Prépare l'aperçu de l'élément sélectionné.
@Observable
final class PreviewLoader {
    enum State: Equatable {
        case empty
        /// Trop gros pour être décompressé sans le demander.
        case onRequest
        case loading
        case ready(URL)
        case failed(EngineError)
    }

    private(set) var state = State.empty
    private var task: Task<Void, Never>?
    private static let automaticLimit: Int64 = 64 << 20

    func show(_ item: ArchiveItem?, in archive: ArchiveModel, force: Bool = false) {
        task?.cancel()
        guard let item, !item.isFolder, !item.isLink else { return state = .empty }
        // Dans une archive solide, il faut décoder tout ce qui précède.
        let cost = archive.listing.solid ? max(item.size ?? 0, archive.listing.archiveSize) : item.size ?? archive.listing.archiveSize
        guard force || cost <= Self.automaticLimit else { return state = .onRequest }
        if item.encrypted, archive.password == nil { return state = .failed(.init(code: "password_required", message: "")) }
        let (url, password) = (archive.url, archive.password)
        task = Task {
            // Laisse passer une rafale de flèches au clavier avant de travailler.
            try? await Task.sleep(for: .milliseconds(120))
            guard !Task.isCancelled else { return }
            state = .loading
            do {
                let file = try await ExtractedItems.extract(item, from: url, password: password)
                if !Task.isCancelled { state = .ready(file) }
            } catch {
                if !Task.isCancelled { state = .failed(.wrap(error)) }
            }
        }
    }
}
