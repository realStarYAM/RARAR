import AppKit
import Observation
import UniformTypeIdentifiers

/// État de l'app : écran affiché, travaux en cours, questions posées.
@Observable
final class AppModel {
    enum Screen {
        case home
        case opening(URL)
        case archive(ArchiveModel)
        case compose(ComposeModel)
    }

    struct PasswordRequest: Identifiable {
        let id = UUID()
        let name: String
        let isRetry: Bool
        let answer: (String?) -> Void
    }

    struct Failure {
        var title: String
        var error: EngineError
    }

    static let shared = AppModel()

    private(set) var screen = Screen.home
    private(set) var operations: [Operation] = []
    private(set) var passwordRequest: PasswordRequest?
    var failure: Failure?

    var archive: ArchiveModel? { if case .archive(let a) = screen { a } else { nil } }
    var hasActiveOperations: Bool { operations.contains(where: \.isActive) }

    // MARK: Ouvrir

    /// Point d'entrée commun au glisser-déposer, au Dock et au Finder.
    func receive(_ urls: [URL], fromFinder: Bool = false) {
        let urls = urls.filter(\.isFileURL)
        guard let first = urls.first else { return }
        if case .compose(let model) = screen { return model.add(urls) }
        guard urls.allSatisfy({ $0.isArchive && !$0.isDirectory }) else { return compose(urls) }
        if urls.count > 1 || (fromFinder && UserDefaults.standard.bool(forKey: Preferences.extractOnOpen)) {
            urls.forEach { extract($0) }
        } else {
            open(first)
        }
    }

    func open(_ url: URL) {
        Task {
            let previous = screen
            screen = .opening(url)
            var password: String?
            while true {
                do {
                    let (listing, tree) = try await Self.read(url, password: password)
                    guard case .opening(url) = screen else { return }
                    screen = .archive(ArchiveModel(url: url, listing: listing, tree: tree, password: password))
                    NSDocumentController.shared.noteNewRecentDocumentURL(url)
                    return
                } catch {
                    let error = EngineError.wrap(error)
                    guard case .opening(url) = screen else { return }
                    if error.needsPassword {
                        if let answer = await askPassword(for: url, isRetry: password != nil) {
                            password = answer
                            continue
                        }
                    } else {
                        failure = Failure(title: "Impossible d’ouvrir « \(url.lastPathComponent) »", error: error)
                    }
                    if case .opening = previous { screen = .home } else { screen = previous }
                    return
                }
            }
        }
    }

    @concurrent
    nonisolated private static func read(_ url: URL, password: String?) async throws(EngineError) -> (ArchiveListing, ArchiveTree) {
        do {
            let listing = try Engine.list(url, password: password)
            return (listing, ArchiveTree(listing.entries))
        } catch {
            throw .wrap(error)
        }
    }

    func compose(_ urls: [URL]) { show(ComposeModel(urls)) }
    func show(_ model: ComposeModel) { screen = .compose(model) }
    func goHome() { screen = .home }

    // MARK: Travaux

    /// Extrait tout, ou seulement `entries`. Sans dossier choisi : à côté de l'archive.
    func extract(_ url: URL, entries: [String] = [], to folder: URL? = nil, from model: ArchiveModel? = nil) {
        // Une sélection garde son arborescence, dans un dossier au nom de l'archive.
        let target = ExtractTarget.smart(folder ?? url.deletingLastPathComponent())
        start(.extract, url, model: model) { password in
            .extract(.init(archivePath: url.path, target: target, password: password, selectedEntries: entries))
        }
    }

    func test(_ url: URL, from model: ArchiveModel? = nil) {
        start(.test, url, model: model) { .test(.init(archivePath: url.path, password: $0)) }
    }

    func create(_ model: ComposeModel) {
        guard model.problem == nil else { return }
        UserDefaults.standard.set(model.format.rawValue, forKey: Preferences.format)
        UserDefaults.standard.set(model.level.rawValue, forKey: Preferences.level)
        let request = model.request()
        guard case .create(let options) = request else { return }
        screen = .home
        start(.create, URL(filePath: options.outputPath), model: nil) { _ in request }
    }

    private func start(_ kind: Operation.Kind, _ url: URL, model: ArchiveModel?,
                       request: @escaping (String?) -> JobRequest) {
        Task {
            var password = model?.password
            while true {
                let operation = Operation(kind: kind, name: url.lastPathComponent)
                operations.append(operation)
                updateDockBadge(while: operation)
                do {
                    let summary = try await operation.run(request(password))
                    model?.password = password
                    if let summary { finished(operation, summary) } else { dismiss(operation) }
                    return
                } catch {
                    if let error = operation.error, error.needsPassword {
                        dismiss(operation)
                        guard let answer = await askPassword(for: url, isRetry: error.code == "invalid_password") else { return }
                        password = answer
                        continue
                    }
                    if !NSApp.isActive { NSApp.requestUserAttention(.informationalRequest) }
                    return
                }
            }
        }
    }

    private func finished(_ operation: Operation, _ summary: JobSummary) {
        if !NSApp.isActive { NSApp.requestUserAttention(.informationalRequest) }
        if operation.kind == .create {
            NSDocumentController.shared.noteNewRecentDocumentURL(URL(filePath: summary.outputPath))
        }
        if operation.kind != .test, UserDefaults.standard.bool(forKey: Preferences.revealWhenDone) {
            reveal(operation)
        }
    }

    func reveal(_ operation: Operation) {
        guard let path = operation.summary?.outputPath else { return }
        NSWorkspace.shared.activateFileViewerSelecting([URL(filePath: path)])
    }

    func dismiss(_ operation: Operation) {
        operation.cancel()
        operations.removeAll { $0.id == operation.id }
    }

    /// Annule tout et attend que les fichiers incomplets soient effacés.
    func cancelAll() async {
        operations.forEach { $0.cancel() }
        while hasActiveOperations { try? await Task.sleep(for: .milliseconds(20)) }
    }

    private func updateDockBadge(while operation: Operation) {
        Task {
            while operation.isActive {
                let percents = operations.filter(\.isActive).compactMap(\.progress.percent)
                let label = percents.isEmpty ? nil : "\(Int(percents.reduce(0, +) / Double(percents.count))) %"
                if NSApp.dockTile.badgeLabel != label { NSApp.dockTile.badgeLabel = label }
                try? await Task.sleep(for: .milliseconds(250))
            }
            if !hasActiveOperations { NSApp.dockTile.badgeLabel = nil }
        }
    }

    // MARK: Questions

    private func askPassword(for url: URL, isRetry: Bool) async -> String? {
        // Une seule question à la fois.
        while passwordRequest != nil { try? await Task.sleep(for: .milliseconds(100)) }
        NSApp.activate()
        return await withCheckedContinuation { continuation in
            passwordRequest = PasswordRequest(name: url.lastPathComponent, isRetry: isRetry) { [weak self] answer in
                self?.passwordRequest = nil
                continuation.resume(returning: answer)
            }
        }
    }

    func unlock(_ model: ArchiveModel) {
        Task {
            var isRetry = false
            while let password = await askPassword(for: model.url, isRetry: isRetry) {
                // Le plus petit fichier chiffré suffit pour vérifier le mot de passe.
                let probe = model.tree.all.filter { $0.encrypted && !$0.isLink }.min { $0.sortSize < $1.sortSize }
                guard let probe else { return }
                do {
                    let file = try await ExtractedItems.extract(probe, from: model.url, password: password)
                    try? FileManager.default.removeItem(at: file)
                    model.password = password
                    return
                } catch {
                    let error = EngineError.wrap(error)
                    guard error.needsPassword else {
                        failure = Failure(title: "Impossible de lire « \(model.name) »", error: error)
                        return
                    }
                    isRetry = true
                }
            }
        }
    }

    /// Choix de fichiers. `archivesOnly` : pour ouvrir ; sinon pour compresser.
    func chooseFiles(archivesOnly: Bool) {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = !archivesOnly
        panel.canChooseDirectories = !archivesOnly
        panel.prompt = archivesOnly ? "Ouvrir" : "Choisir"
        panel.message = archivesOnly ? "Choisir une archive à ouvrir" : "Choisir les fichiers et les dossiers à compresser"
        if archivesOnly {
            panel.allowedContentTypes = URL.archiveExtensions.compactMap { UTType(filenameExtension: $0) }
        }
        guard panel.runModal() == .OK, !panel.urls.isEmpty else { return }
        if archivesOnly { open(panel.urls[0]) }
        else if case .compose(let model) = screen { model.add(panel.urls) }
        else { compose(panel.urls) }
    }

    func chooseFolder(prompt: String, message: String, startingAt folder: URL) -> URL? {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.canCreateDirectories = true
        panel.directoryURL = folder
        panel.prompt = prompt
        panel.message = message
        return panel.runModal() == .OK ? panel.url : nil
    }

    func extractChoosingFolder(_ model: ArchiveModel, entries: [String] = []) {
        let folder = model.url.deletingLastPathComponent()
        guard let folder = chooseFolder(prompt: "Extraire", message: "Où extraire « \(model.name) » ?", startingAt: folder)
        else { return }
        extract(model.url, entries: entries, to: folder, from: model)
    }
}
