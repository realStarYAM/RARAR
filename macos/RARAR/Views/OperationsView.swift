import SwiftUI

/// Travaux en cours et terminés, posés en bas de la fenêtre.
struct OperationsView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        if !model.operations.isEmpty {
            GlassEffectContainer(spacing: 8) {
                ScrollView {
                    VStack(spacing: 8) {
                        ForEach(model.operations.reversed()) { OperationCard(operation: $0) }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 8)
                }
                .scrollBounceBehavior(.basedOnSize)
                .scrollIndicators(.never)
                .frame(maxWidth: 640, maxHeight: 210)
                .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.bottom, 8)
            .transition(.move(edge: .bottom).combined(with: .opacity))
        }
    }
}

struct OperationCard: View {
    @Environment(AppModel.self) private var model
    @Environment(\.appStyle) private var style
    let operation: Operation

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: symbol)
                .font(.title2)
                .foregroundStyle(tint)
                .frame(width: 28)
                .contentTransition(.symbolEffect(.replace))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 5) {
                Text(title).fontWeight(.medium).lineLimit(1).truncationMode(.middle)
                if operation.isActive {
                    SignatureProgress(kind: operation.kind, value: operation.progress.percent.map { $0 / 100 },
                                      isPaused: operation.state == .paused)
                        .accessibilityElement()
                        .accessibilityLabel(title)
                        .accessibilityValue(status)
                }
                Text(status)
                    .font(.callout.monospacedDigit())
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                    .help(operation.error?.message ?? operation.progress.currentFile)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            buttons
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
        .card(cornerRadius: 22)
        .accessibilityElement(children: .contain)
    }

    private var buttons: some View {
        HStack(spacing: 8) {
            if operation.isActive {
                let isPaused = operation.state == .paused
                Button(isPaused ? "Reprendre" : "Mettre en pause", systemImage: isPaused ? "play.fill" : "pause.fill") {
                    operation.togglePause()
                }
                .help(isPaused ? "Reprendre" : "Mettre en pause")
                Button("Annuler", systemImage: "xmark") { operation.cancel() }
                    .help("Annuler et effacer le travail incomplet")
            } else {
                if operation.state == .finished, operation.kind != .test {
                    Button("Afficher dans le Finder", systemImage: "folder") { model.reveal(operation) }
                        .help("Afficher dans le Finder")
                }
                Button("Fermer", systemImage: "xmark") { model.dismiss(operation) }.help("Fermer")
            }
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.bordered)
        .buttonBorderShape(.circle)
        .controlSize(.large)
    }

    private var symbol: String {
        switch operation.state {
        case .finished: "checkmark.circle.fill"
        case .failed: "exclamationmark.triangle.fill"
        default:
            switch operation.kind {
            case .create: "arrow.down.right.and.arrow.up.left"
            case .extract: "arrow.up.left.and.arrow.down.right"
            case .test: "checkmark.shield"
            }
        }
    }

    private var tint: Color {
        switch operation.state {
        case .finished: .green
        case .failed: .orange
        default: style.map { Color(hex: $0.link) } ?? .accentColor
        }
    }

    private var title: String {
        switch (operation.kind, operation.state) {
        // Le nom retenu : l'archive est numérotée si un autre travail a pris le nom entre-temps.
        case (.create, .finished):
            "\(operation.summary.map { URL(filePath: $0.outputPath).lastPathComponent } ?? operation.name) est prête"
        case (.extract, .finished): "\(operation.name) est extraite"
        case (.test, .finished): "\(operation.name) est intacte"
        case (.create, .failed): "Compression impossible : \(operation.name)"
        case (.extract, .failed): "Extraction impossible : \(operation.name)"
        case (.test, .failed): "\(operation.name) a un problème"
        case (.create, _): "Compression de \(operation.name)"
        case (.extract, _): "Extraction de \(operation.name)"
        case (.test, _): "Vérification de \(operation.name)"
        }
    }

    private var status: String {
        if let error = operation.error { return error.localizedDescription }
        guard let s = operation.summary else {
            return Phrase.status(operation.progress, paused: operation.state == .paused)
        }
        var parts = [Phrase.files(s.filesProcessed)]
        if let size = s.archiveSize {
            let saved = s.bytesProcessed > size ? Int(100 - Double(size) / Double(s.bytesProcessed) * 100) : 0
            parts.append(saved > 0 ? "\(size.asFileSize), soit \(saved) % de moins" : size.asFileSize)
        } else {
            parts.append(s.bytesProcessed.asFileSize)
        }
        parts.append("en \(Phrase.duration(milliseconds: s.elapsedMs))")
        if s.skipped > 0 { parts.append(Phrase.count(s.skipped, "élément ignoré", "éléments ignorés")) }
        return parts.joined(separator: "  ·  ")
    }
}
