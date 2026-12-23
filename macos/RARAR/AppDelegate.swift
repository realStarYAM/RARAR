import AppKit
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var model: AppModel { .shared }

    func applicationWillFinishLaunching(_ notification: Notification) {
        Preferences.registerDefaults()
        ExtractedItems.removeAll()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.servicesProvider = self
        NSUpdateDynamicServices()
    }

    /// Double-clic dans le Finder, « Ouvrir avec », ou dépôt sur l'icône du Dock.
    func application(_ application: NSApplication, open urls: [URL]) {
        model.receive(urls, fromFinder: true)
        showMainWindow()
    }

    private func showMainWindow() {
        NSApp.windows.first { $0.identifier?.rawValue.hasPrefix("main") == true }?.makeKeyAndOrderFront(nil)
        NSApp.activate()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard model.hasActiveOperations else { return .terminateNow }
        let alert = NSAlert()
        alert.messageText = "Quitter RARAR et arrêter le travail en cours ?"
        alert.informativeText = "Les fichiers incomplets seront effacés. Les originaux ne changent pas."
        alert.addButton(withTitle: "Continuer le travail")
        alert.addButton(withTitle: "Arrêter et quitter").hasDestructiveAction = true
        guard alert.runModal() == .alertSecondButtonReturn else { return .terminateCancel }
        Task {
            await model.cancelAll()
            sender.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }

    func applicationWillTerminate(_ notification: Notification) { ExtractedItems.removeAll() }

    // MARK: Services du Finder (menu contextuel), déclarés dans Info.plist

    @objc func compressFiles(_ pasteboard: NSPasteboard, userData: String, error: AutoreleasingUnsafeMutablePointer<NSString>) {
        let urls = files(in: pasteboard)
        guard !urls.isEmpty else { return }
        model.compose(urls)
        showMainWindow()
    }

    @objc func extractArchives(_ pasteboard: NSPasteboard, userData: String, error: AutoreleasingUnsafeMutablePointer<NSString>) {
        let archives = files(in: pasteboard).filter(\.isArchive)
        guard !archives.isEmpty else {
            error.pointee = "Aucune archive dans la sélection."
            return
        }
        archives.forEach { model.extract($0) }
        showMainWindow()
    }

    private func files(in pasteboard: NSPasteboard) -> [URL] {
        pasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
    }
}
