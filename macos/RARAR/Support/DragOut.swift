import Foundation
import UniformTypeIdentifiers

/// Glisser un élément de l'archive vers le Finder : il n'est extrait qu'au moment du dépôt.
enum DragOut {
    static func provider(for item: ArchiveItem, in model: ArchiveModel) -> NSItemProvider? {
        if item.encrypted, model.password == nil { return nil }
        return provider(for: item, archive: model.url, password: model.password)
    }

    nonisolated static func provider(for item: ArchiveItem, archive: URL, password: String?) -> NSItemProvider {
        let provider = NSItemProvider()
        provider.suggestedName = item.name
        let type: UTType = item.isFolder ? .folder : item.contentType.isDynamic ? .data : item.contentType
        // Appelé par le système sur un thread quelconque.
        provider.registerFileRepresentation(for: type, visibility: .all, openInPlace: false) { @Sendable completion in
            let progress = Progress(totalUnitCount: 1)
            nonisolated(unsafe) let completion = completion
            let task = Task.detached {
                do {
                    let file = try await ExtractedItems.extract(item, from: archive, password: password)
                    progress.completedUnitCount = 1
                    completion(file, false, nil)
                } catch {
                    completion(nil, false, error)
                }
            }
            progress.cancellationHandler = { task.cancel() }
            return progress
        }
        return provider
    }
}
