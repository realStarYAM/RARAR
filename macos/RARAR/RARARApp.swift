import SwiftUI

@main
struct RARARApp: App {
    @NSApplicationDelegateAdaptor private var delegate: AppDelegate
    private let model = AppModel.shared

    var body: some Scene {
        Window("RARAR", id: "main") {
            MainView().styled().environment(model)
        }
        .defaultSize(width: 980, height: 640)
        .commands { AppCommands(model: model) }

        Window("À propos de RARAR", id: "about") { AboutView().styled() }
            .windowResizability(.contentSize)
            .restorationBehavior(.disabled)
            .defaultLaunchBehavior(.suppressed)

        Window("Licences et crédits", id: "licenses") { LicensesView().styled() }
            .defaultSize(width: 760, height: 600)
            .restorationBehavior(.disabled)
            .defaultLaunchBehavior(.suppressed)

        Settings { SettingsView().styled() }
    }
}

private struct AppCommands: Commands {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some Commands {
        CommandGroup(replacing: .appInfo) {
            Button("À propos de RARAR") { openWindow(id: "about") }
        }
        CommandGroup(replacing: .newItem) {
            Button("Ouvrir une archive…", systemImage: "archivebox") { run { model.chooseFiles(archivesOnly: true) } }
                .keyboardShortcut("o")
            Button("Nouvelle archive…", systemImage: "arrow.down.right.and.arrow.up.left") { run { model.chooseFiles(archivesOnly: false) } }
                .keyboardShortcut("n")
        }
        CommandMenu("Archive") {
            let archive = model.archive
            Group {
                Button("Tout extraire ici") { archive.map { model.extract($0.url, from: $0) } }
                    .keyboardShortcut("e")
                Button("Tout extraire vers…") { archive.map { model.extractChoosingFolder($0) } }
                    .keyboardShortcut("e", modifiers: [.command, .shift])
                Button("Vérifier l’archive") { archive.map { model.test($0.url, from: $0) } }
                    .keyboardShortcut("t")
                Divider()
                Button("Dossier parent") { archive?.goUp() }
                    .keyboardShortcut(.upArrow)
                    .disabled(archive?.folder.isEmpty ?? true)
                Button("Fermer l’archive") { model.goHome() }
                    .keyboardShortcut("w", modifiers: [.command, .shift])
            }
            .disabled(archive == nil)
        }
        CommandGroup(replacing: .help) {
            Button("Licences et crédits") { openWindow(id: "licenses") }
        }
    }

    private func run(_ action: () -> Void) {
        openWindow(id: "main")
        action()
    }
}
