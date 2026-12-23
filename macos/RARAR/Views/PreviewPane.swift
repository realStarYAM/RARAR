import QuickLookUI
import SwiftUI

/// Aperçu et informations de l'élément sélectionné.
struct PreviewPane: View {
    @Environment(AppModel.self) private var app
    let item: ArchiveItem?
    let selectionCount: Int
    let model: ArchiveModel
    let preview: PreviewLoader

    var body: some View {
        if let item {
            VStack(spacing: 14) {
                content(item).frame(maxWidth: .infinity, maxHeight: .infinity)
                details(item)
            }
            .padding(14)
        } else {
            ContentUnavailableView(
                selectionCount > 1 ? "\(selectionCount) éléments sélectionnés" : "Aucune sélection",
                systemImage: "eye",
                description: Text(selectionCount > 1 ? "Les faire glisser vers le Finder pour les extraire." : "Choisir un fichier pour le voir ici."))
        }
    }

    @ViewBuilder
    private func content(_ item: ArchiveItem) -> some View {
        switch preview.state {
        case .ready(let url):
            QuickLookView(url: url).clipShape(.rect(cornerRadius: 12))
        case .loading:
            ProgressView().controlSize(.small)
        case .onRequest:
            placeholder(item) {
                Button("Charger l’aperçu") { preview.show(item, in: model, force: true) }.buttonStyle(.glass)
            }
        case .failed(let error) where error.needsPassword:
            placeholder(item) {
                Button("Déverrouiller", systemImage: "lock.open") { app.unlock(model) }.buttonStyle(.glass)
            }
        case .failed(let error):
            placeholder(item) {
                Text(error.localizedDescription).font(.callout).foregroundStyle(.secondary).multilineTextAlignment(.center)
            }
        case .empty:
            placeholder(item) { EmptyView() }
        }
    }

    private func placeholder(_ item: ArchiveItem, @ViewBuilder extra: () -> some View) -> some View {
        VStack(spacing: 14) {
            Image(nsImage: FileIcons.icon(for: item)).resizable().frame(width: 96, height: 96).accessibilityHidden(true)
            extra()
        }
    }

    private func details(_ item: ArchiveItem) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(item.name).font(.headline).lineLimit(3).textSelection(.enabled)
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 10, verticalSpacing: 4) {
                row("Type", item.contentType.localizedDescription?.capitalizedSentence ?? "Document")
                if item.isFolder { row("Contenu", Phrase.count(Int64(model.tree.contents(of: item.id).count), "élément", "éléments")) }
                if let size = item.size { row("Taille", size.asFileSize) }
                if let packed = item.packedSize { row("Compressé", packed.asFileSize) }
                if let date = item.modified { row("Modifié", date.formatted(date: .long, time: .shortened)) }
            }
            .font(.callout)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func row(_ label: String, _ value: String) -> some View {
        GridRow {
            Text(label).foregroundStyle(.secondary).gridColumnAlignment(.trailing)
            Text(value).textSelection(.enabled)
        }
        .accessibilityElement(children: .combine)
    }
}

private extension String {
    var capitalizedSentence: String { prefix(1).uppercased() + dropFirst() }
}

/// Le moteur d'aperçu du système, celui du Finder.
private struct QuickLookView: NSViewRepresentable {
    let url: URL

    func makeNSView(context: Context) -> QLPreviewView {
        let view = QLPreviewView(frame: .zero, style: .compact)!
        view.shouldCloseWithWindow = false
        view.autostarts = false
        return view
    }

    func updateNSView(_ view: QLPreviewView, context: Context) {
        if (view.previewItem as? NSURL) as URL? != url { view.previewItem = url as NSURL }
    }

    static func dismantleNSView(_ view: QLPreviewView, coordinator: ()) { view.close() }
}
