import Foundation
import Testing
@testable import RARAR

private func entry(_ path: String, size: Int64? = 10, dir: Bool = false, packed: Int64? = 5) -> ArchiveEntry {
    ArchiveEntry(path: path, isDir: dir, isLink: false, size: dir ? nil : size, compressedSize: dir ? nil : packed,
                 modified: 1_000_000_000, encrypted: false)
}

@Suite struct ArchiveTreeTests {
    @Test func missingFoldersAreRebuilt() {
        let tree = ArchiveTree([entry("a/b/c.txt"), entry("a/d.txt", size: 7), entry("e.txt")])
        #expect(Set(tree.contents(of: "").map(\.name)) == ["a", "e.txt"])
        #expect(tree.contents(of: "a").first { $0.name == "b" }?.size == 10)
        let a = tree.contents(of: "").first { $0.name == "a" }
        #expect(a?.isFolder == true && a?.size == 17 && a?.packedSize == 10)
    }

    @Test func declaredFoldersKeepTheirDateAndAreNotDuplicated() {
        let tree = ArchiveTree([entry("a/x.txt"), entry("a", dir: true), entry("vide", dir: true)])
        #expect(tree.contents(of: "").count == 2)
        #expect(tree.contents(of: "").first { $0.name == "a" }?.modified != nil)
        #expect(tree.contents(of: "vide").isEmpty)
    }

    @Test func searchIgnoresCaseAndAccents() {
        let tree = ArchiveTree([entry("Photos/Été 2026.jpg"), entry("autre/ete.txt"), entry("rien.txt")])
        #expect(tree.search("ete", in: "").count == 2)
        #expect(tree.search("ete", in: "Photos").map(\.name) == ["Été 2026.jpg"])
    }

    @Test func largeArchivesStayFast() {
        let entries = (0..<60_000).map { entry("dossier \($0 % 300)/sous/fichier \($0).txt") }
        let time = ContinuousClock().measure { _ = ArchiveTree(entries) }
        #expect(time < .seconds(2))
    }

    @Test func navigation() {
        let listing = ArchiveListing(format: .zip, formatLabel: "ZIP", archiveSize: 5, totalUncompressed: 20, fileCount: 2,
                                     folderCount: 2, hasEncryptedEntries: false, solid: false,
                                     entries: [entry("a/b/c.txt"), entry("z.txt")])
        let model = ArchiveModel(url: URL(filePath: "/tmp/x.zip"), listing: listing, tree: ArchiveTree(listing.entries), password: nil)
        #expect(model.rows.map(\.name) == ["a", "z.txt"])
        model.enter("a/b")
        #expect(model.rows.map(\.name) == ["c.txt"])
        #expect(model.pathComponents.map(\.name) == ["x.zip", "a", "b"])
        model.goUp()
        #expect(model.folder == "a" && model.selection == ["a/b"])
        model.search = "c"
        #expect(model.rows.map(\.id) == ["a/b/c.txt"])
        #expect(model.selection.isEmpty)
    }
}
