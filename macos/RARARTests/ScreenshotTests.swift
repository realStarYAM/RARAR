import AppKit
import SwiftUI
import Testing
@testable import RARAR

/// Capture chaque écran, en clair et en sombre, pour contrôler l'interface à l'œil.
///
///     TEST_RUNNER_RARAR_SCREENSHOTS=/dossier TEST_RUNNER_RARAR_DEMO=/archives xcodebuild test …
///
/// L'app photographie ses propres fenêtres : aucune autorisation d'enregistrement n'est nécessaire.
@Suite(.serialized, .enabled(if: ProcessInfo.processInfo.environment["RARAR_SCREENSHOTS"] != nil))
struct ScreenshotTests {
    private let output = URL(filePath: ProcessInfo.processInfo.environment["RARAR_SCREENSHOTS"] ?? "/tmp", directoryHint: .isDirectory)
    private let demo = URL(filePath: ProcessInfo.processInfo.environment["RARAR_DEMO"] ?? "/tmp", directoryHint: .isDirectory)
    private var model: AppModel { .shared }

    @Test func everyScreen() async throws {
        try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
        UserDefaults.standard.set(false, forKey: Preferences.revealWhenDone)
        defer { UserDefaults.standard.removeObject(forKey: Preferences.revealWhenDone) }
        let window = try #require(await waitForWindow())
        window.setContentSize(NSSize(width: 980, height: 640))
        window.makeKeyAndOrderFront(nil)
        ActiveLook.enable()
        defer { NSDocumentController.shared.clearRecentDocuments(nil) }

        for (name, appearance) in [("clair", NSAppearance.Name.aqua), ("sombre", .darkAqua)] {
            NSApp.appearance = NSAppearance(named: appearance)
            model.goHome()
            try await shot(window, "\(name)-1-accueil")

            model.open(demo.appending(path: "Voyage.zip"))
            let archive = try #require(await waitForArchive())
            archive.enter("Voyage à Lisbonne/Photos")
            archive.selection = ["Voyage à Lisbonne/Photos/Plage.jpg"]
            try await shot(window, "\(name)-2-archive", wait: 2)
            archive.search = "it"
            try await shot(window, "\(name)-3-recherche")

            model.goHome()
            let compose = ComposeModel([demo.appending(path: "Voyage à Lisbonne"), demo.appending(path: "Voyage.zip")])
            compose.encrypts = true
            compose.password = "lisbonne"
            compose.confirmation = "lisbonne"
            model.show(compose)
            try await shot(window, "\(name)-4-compresser")

            model.goHome()
            let target = output.appending(path: "essai-\(UUID().uuidString)", directoryHint: .isDirectory)
            try FileManager.default.createDirectory(at: target, withIntermediateDirectories: true)
            model.extract(demo.appending(path: "Gros.7z"), to: target)
            model.extract(demo.appending(path: "Voyage.zip"), to: target)
            try await shot(window, "\(name)-5-travaux", wait: 0.7)
            while model.hasActiveOperations { try await Task.sleep(for: .milliseconds(50)) }
            model.open(demo.appending(path: "Coffre.7z"))
            try await Task.sleep(for: .seconds(1))
            try await shot(window.attachedSheet ?? window, "\(name)-6-mot-de-passe")
            model.passwordRequest?.answer(nil)
            model.operations.forEach { model.dismiss($0) }

            let work = ComposeModel([demo.appending(path: "Projet")])
            work.format = .sevenZ
            work.level = .normal
            work.folder = target
            model.create(work)
            try await shot(window, "\(name)-8-compression", wait: 4)
            model.operations.last?.togglePause()
            try await shot(window, "\(name)-8-pause")
            model.operations.last?.cancel()
            while model.hasActiveOperations { try await Task.sleep(for: .milliseconds(50)) }
            #expect(try FileManager.default.contentsOfDirectory(atPath: target.path).allSatisfy { !$0.contains("Projet.7z") })
            try FileManager.default.removeItem(at: target)
        }
        NSApp.appearance = nil
    }

    /// Chaque style, sur l'accueil et sur une archive.
    @Test func everyStyle() async throws {
        let window = try #require(await waitForWindow())
        window.setContentSize(NSSize(width: 980, height: 640))
        ActiveLook.enable()
        defer {
            UserDefaults.standard.removeObject(forKey: Preferences.style)
            model.goHome()
        }
        for style in Engine.styles {
            UserDefaults.standard.set(style.id, forKey: Preferences.style)
            model.goHome()
            try await shot(window, "style-\(style.id)-1-accueil", wait: 0.6)
            model.open(demo.appending(path: "Voyage.zip"))
            _ = try #require(await waitForArchive())
            try await shot(window, "style-\(style.id)-2-archive", wait: 0.6)
        }
    }

    /// Ouvre les vraies fenêtres, par les menus.
    @Test func smallWindows() async throws {
        _ = try #require(await waitForWindow())
        ActiveLook.enable()
        for (name, appearance) in [("clair", NSAppearance.Name.aqua), ("sombre", .darkAqua)] {
            NSApp.appearance = NSAppearance(named: appearance)
            for (title, file) in [("À propos de RARAR", "a-propos"), ("Réglages", "reglages"), ("Licences et crédits", "licences")] {
                let before = Set(NSApp.windows.filter(\.isVisible).map(\.windowNumber))
                try choose(title)
                try await Task.sleep(for: .milliseconds(600))
                let window = try #require(NSApp.windows.first { $0.isVisible && !before.contains($0.windowNumber) }, "\(title)")
                if file != "reglages" { #expect(window.title == title && window.titleVisibility == .visible) }
                try await shot(window, "\(name)-7-\(file)", wait: 0.4)
                window.close()
            }
        }
        NSApp.appearance = nil
    }

    private func choose(_ title: String) throws {
        for menu in try #require(NSApp.mainMenu).items.compactMap(\.submenu) {
            menu.update()
            if let index = menu.items.firstIndex(where: { $0.title.hasPrefix(title) }) { return menu.performActionForItem(at: index) }
        }
        Issue.record("menu introuvable : \(title)")
    }

    private func waitForWindow() async -> NSWindow? {
        for _ in 0..<100 {
            if let w = NSApp.windows.first(where: { $0.identifier?.rawValue.hasPrefix("main") == true && $0.isVisible }) { return w }
            try? await Task.sleep(for: .milliseconds(50))
        }
        return nil
    }

    private func waitForArchive() async -> ArchiveModel? {
        for _ in 0..<100 {
            if let archive = model.archive { return archive }
            try? await Task.sleep(for: .milliseconds(50))
        }
        return nil
    }

    private func shot(_ window: NSWindow, _ name: String, wait: Double = 1) async throws {
        try await Task.sleep(for: .seconds(wait))
        typealias Capture = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
        // Retirée des en-têtes Swift, mais toujours présente, et permise sur ses propres fenêtres.
        let symbol = try #require(dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage"))
        let capture = unsafeBitCast(symbol, to: Capture.self)
        let onlyThisWindow: UInt32 = 1 << 3, bestResolution: UInt32 = 1 << 3
        let image = try #require(capture(.null, onlyThisWindow, UInt32(window.windowNumber), bestResolution)?.takeRetainedValue())
        let png = try #require(NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]))
        try png.write(to: output.appending(path: "\(name).png"))
    }
}

/// macOS refuse qu'un test passe devant les autres apps, et grise alors les boutons.
/// Fait croire aux fenêtres de l'app de test qu'elles sont actives, pour photographier leur vrai aspect.
private enum ActiveLook {
    private static var isEnabled = false

    static func enable() {
        guard !isEnabled else { return }
        isEnabled = true
        let yes: @convention(block) (AnyObject) -> Bool = { _ in true }
        let imp = imp_implementationWithBlock(yes)
        for name in ["isKeyWindow", "isMainWindow", "hasKeyAppearance", "hasMainAppearance", "_hasKeyAppearance",
                     "_hasMainAppearance", "_hasActiveAppearance", "_hasActiveControls"] {
            if let method = class_getInstanceMethod(NSWindow.self, Selector(name)) { method_setImplementation(method, imp) }
        }
        if let method = class_getInstanceMethod(NSApplication.self, #selector(getter: NSApplication.isActive)) {
            method_setImplementation(method, imp)
        }
        let center = NotificationCenter.default
        center.post(name: NSApplication.didBecomeActiveNotification, object: NSApp)
        for window in NSApp.windows {
            center.post(name: NSWindow.didBecomeKeyNotification, object: window)
            center.post(name: NSWindow.didBecomeMainNotification, object: window)
        }
    }
}
