import SwiftUI

struct HomeView: View {
    @Environment(AppModel.self) private var model
    let isTargeted: Bool

    @State private var recents: [URL] = []

    var body: some View {
        // Défile seulement si la fenêtre est trop basse, par exemple avec plusieurs travaux affichés.
        ScrollView {
            VStack(spacing: 24) {
                dropPanel
                if !recents.isEmpty, model.operations.isEmpty { recentList }
            }
            .padding(24)
            .frame(maxWidth: .infinity)
        }
        .defaultScrollAnchor(.center)
        .scrollEdgeEffectHidden(true, for: .all)
        .scrollBounceBehavior(.basedOnSize)
        .scrollIndicators(.never)
        .onAppear {
            recents = NSDocumentController.shared.recentDocumentURLs
                .filter { FileManager.default.fileExists(atPath: $0.path) }.prefix(3).map { $0 }
        }
    }

    private var dropPanel: some View {
        VStack(spacing: 18) {
            HStack(spacing: isTargeted ? 14 : 34) {
                arrow("chevron.compact.right")
                Image(.logo)
                    .resizable()
                    .frame(width: 116, height: 116)
                    .shadow(color: .indigoGlow.opacity(0.35), radius: 22, y: 10)
                    .accessibilityHidden(true)
                arrow("chevron.compact.left")
            }
            VStack(spacing: 6) {
                Text(isTargeted ? "Relâcher pour continuer" : "Déposer une archive ou des fichiers")
                    .font(.title2.weight(.semibold))
                    .contentTransition(.opacity)
                Text("RARAR ouvre les archives RAR, ZIP, 7z, TAR, GZ et ZST,\net compresse tout le reste.")
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
            }
            GlassEffectContainer(spacing: 12) {
                HStack(spacing: 12) {
                    Button { model.chooseFiles(archivesOnly: true) } label: {
                        Label("Ouvrir une archive", systemImage: "archivebox").frame(minWidth: 150)
                    }
                    .buttonStyle(.glass)
                    Button { model.chooseFiles(archivesOnly: false) } label: {
                        Label("Compresser", systemImage: "arrow.down.right.and.arrow.up.left").frame(minWidth: 150)
                    }
                    .buttonStyle(.glassProminent)
                }
                .controlSize(.extraLarge)
            }
        }
        .padding(.horizontal, 48)
        .padding(.vertical, 36)
        .glassEffect(isTargeted ? .regular.tint(.accentColor.opacity(0.18)) : .regular, in: .rect(cornerRadius: 36))
        .scaleEffect(isTargeted ? 0.97 : 1)
        .animation(.spring(duration: 0.35, bounce: 0.3), value: isTargeted)
    }

    /// Les deux flèches du logo : elles se resserrent quand des fichiers arrivent.
    private func arrow(_ symbol: String) -> some View {
        Image(systemName: symbol)
            .font(.system(size: 44, weight: .light))
            .foregroundStyle(isTargeted ? AnyShapeStyle(.tint) : AnyShapeStyle(.tertiary))
            .accessibilityHidden(true)
    }

    private var recentList: some View {
        VStack(spacing: 10) {
            Text("Récentes").font(.subheadline.weight(.medium)).foregroundStyle(.secondary)
            HStack(spacing: 10) {
                ForEach(recents, id: \.self) { url in
                    Button { model.open(url) } label: {
                        Label { Text(url.lastPathComponent).lineLimit(1).truncationMode(.middle) } icon: {
                            Image(nsImage: NSWorkspace.shared.icon(forFile: url.path)).resizable().frame(width: 18, height: 18)
                        }
                        .frame(maxWidth: 200)
                    }
                    .buttonStyle(.glass)
                    .controlSize(.large)
                    .help(url.path)
                }
            }
        }
    }
}
