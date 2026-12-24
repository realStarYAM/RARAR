import Foundation
import Testing
@testable import RARAR

/// Dossier temporaire effacé à la fin du test.
private final class Folder {
    let url = FileManager.default.temporaryDirectory.appending(path: "rarar-tests-\(UUID().uuidString)", directoryHint: .isDirectory)
    init() throws { try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true) }
    deinit { try? FileManager.default.removeItem(at: url) }
    func write(_ name: String, _ text: String) throws -> URL {
        let file = url.appending(path: name)
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        try text.write(to: file, atomically: true, encoding: .utf8)
        return file
    }
    var names: [String] { ((try? FileManager.default.contentsOfDirectory(atPath: url.path)) ?? []).sorted() }
}

@Suite struct EngineTests {
    @Test(arguments: [ArchiveFormat.zip, .sevenZ])
    func createListExtract(format: ArchiveFormat) async throws {
        let f = try Folder()
        _ = try f.write("projet/été ❤️.txt", "bonjour")
        let model = ComposeModel([f.url.appending(path: "projet")])
        #expect(model.name == "projet" && model.folder.standardizedFileURL == f.url.standardizedFileURL)
        model.format = format
        model.encrypts = true
        model.password = "clé 🔑"
        #expect(model.problem != nil)
        model.confirmation = "clé 🔑"
        #expect(model.problem == nil)

        let create = Operation(kind: .create, name: "projet")
        let summary = try #require(try await create.run(model.request()))
        #expect(create.state == .finished && summary.filesProcessed == 1)
        let archive = URL(filePath: summary.outputPath)

        if format == .sevenZ {
            #expect(throws: EngineError.self) { try Engine.list(archive, password: nil) }
        }
        let listing = try Engine.list(archive, password: "clé 🔑")
        #expect(listing.hasEncryptedEntries)
        let item = try #require(ArchiveTree(listing.entries).contents(of: "projet").first)
        #expect(item.name == "été ❤️.txt")

        let file = try await ExtractedItems.extract(item, from: archive, password: "clé 🔑")
        #expect(try String(contentsOf: file, encoding: .utf8) == "bonjour")
        await #expect(throws: EngineError(code: "invalid_password", message: "wrong password")) {
            try await ExtractedItems.extract(item, from: archive, password: "non")
        }
        // Le dossier existe déjà : la copie est numérotée, l'original intact.
        let again = try await Engine.run(.extract(.init(archivePath: archive.path, target: .smart(f.url), password: "clé 🔑")))
        #expect(again.outputPath.hasSuffix("/projet 2"))
    }

    @Test func pauseAndCancelLeaveNothing() async throws {
        let f = try Folder()
        let big = f.url.appending(path: "gros.bin")
        var generator = SystemRandomNumberGenerator()
        let words = (0..<(6 << 20)).map { _ in generator.next() }
        try words.withUnsafeBytes { Data($0) }.write(to: big)
        let operation = Operation(kind: .create, name: "gros.7z")
        let run = Task {
            try await operation.run(.create(.init(inputs: [big.path], outputPath: f.url.appending(path: "gros.7z").path,
                                                  format: .sevenZ, level: .maximum, excludeJunk: true)))
        }
        try await Task.sleep(for: .milliseconds(150))
        operation.togglePause()
        #expect(operation.state == .paused)
        try await Task.sleep(for: .milliseconds(250))
        #expect(operation.state == .paused)
        operation.togglePause()
        #expect(operation.state == .running)
        operation.cancel()
        #expect(try await run.value == nil)
        #expect(operation.state == .cancelled && f.names == ["gros.bin"])
    }

    @Test func dragProviderDeliversTheFile() async throws {
        let f = try Folder()
        let source = try f.write("note.txt", "contenu")
        let archive = f.url.appending(path: "a.zip")
        _ = try await Engine.run(.create(.init(inputs: [source.path], outputPath: archive.path, format: .zip, level: .normal, excludeJunk: true)))
        let item = try #require(ArchiveTree(try Engine.list(archive, password: nil).entries).all.first)
        let provider = DragOut.provider(for: item, archive: archive, password: nil)
        let text = try await withCheckedThrowingContinuation { (c: CheckedContinuation<String, any Error>) in
            _ = provider.loadFileRepresentation(for: .plainText) { url, _, error in
                c.resume(with: Result { try String(contentsOf: url ?? { throw error ?? EngineError.internalError }(), encoding: .utf8) })
            }
        }
        #expect(text == "contenu")
    }

    @Test func errorsAreTranslated() {
        #expect(throws: EngineError.self) { try Engine.list(URL(filePath: "/nulle/part.zip"), password: nil) }
        for code in ["password_required", "invalid_password", "corrupt", "unsupported", "unsafe_path", "missing_volume",
                     "disk_full", "permission", "read_only", "not_found", "already_exists", "io"] {
            let text = EngineError(code: code, message: "missing volume: /a/film.part1.rar").localizedDescription
            #expect(!text.contains("inattendue"), "\(code)")
        }
        #expect(EngineError(code: "missing_volume", message: "missing volume: /a/film.part1.rar").localizedDescription.contains("film.part1.rar"))
    }
}

@Suite struct FormattingTests {
    @Test func durations() {
        #expect(Phrase.duration(milliseconds: 200) == "1 s")
        #expect(Phrase.duration(milliseconds: 59_000) == "59 s")
        #expect(Phrase.duration(milliseconds: 200_000) == "3 min 20 s")
        #expect(Phrase.duration(milliseconds: 3_900_000) == "1 h 05 min")
    }

    @Test func counts() {
        #expect(Phrase.files(0) == "0 fichier")
        #expect(Phrase.files(1) == "1 fichier")
        #expect(Phrase.files(2) == "2 fichiers")
    }

    @Test func archiveDetection() {
        #expect(URL(filePath: "/a/Film.RAR").isArchive)
        #expect(URL(filePath: "/a/film.r07").isArchive)
        #expect(URL(filePath: "/a/x.tar.zst").isArchive)
        #expect(!URL(filePath: "/a/rapport.pdf").isArchive)
    }

    @Test func outputNames() throws {
        let f = try Folder()
        let file = try f.write("a.txt", "x")
        let model = ComposeModel([file])
        #expect(model.name == "a")
        model.format = .zip
        model.name = "mon/nom.zip"
        #expect(model.outputURL.lastPathComponent == "mon-nom.zip")
        model.name = "  "
        #expect(model.problem != nil)
        _ = try f.write("a 2.txt", "x")
        #expect(file.unique.lastPathComponent == "a 3.txt")
    }

    @Test func styles() throws {
        #expect(Engine.styles.count == 25)
        #expect(Set(Engine.styles.map(\.id)).count == 25)
        #expect(try #require(Engine.styles.first { $0.id == "windows-95" }).controls == .bevel)
        #expect(Engine.styles.allSatisfy { $0.background.count == 3 && $0.signature.count == 2 })
    }
}
