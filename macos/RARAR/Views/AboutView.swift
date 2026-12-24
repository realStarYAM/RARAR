import SwiftUI

/// Les crédits des projets d'origine sont dans la fenêtre « Licences et crédits » (menu Aide).
struct AboutView: View {
    @Environment(\.appStyle) private var style
    private var version: String { Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "" }

    var body: some View {
        VStack(spacing: 16) {
            Image(.logo)
                .resizable()
                .frame(width: 128, height: 128)
                .shadow(color: .indigoGlow.opacity(0.4), radius: 24, y: 10)
                .accessibilityLabel("Logo RARAR")
            VStack(spacing: 4) {
                Text("RARAR").font(.largeTitle.bold())
                Text("Deux amis, une compression.").font(.title3).foregroundStyle(.secondary)
            }
            VStack(spacing: 4) {
                Text("Créé par Rodrigue & Adel").fontWeight(.medium)
                Text("Version \(version)").foregroundStyle(.secondary).font(.callout)
            }
        }
        .padding(.horizontal, 40)
        .padding(.top, 12)
        .padding(.bottom, 32)
        .frame(width: 420)
        .containerBackground(for: .window) { Backdrop(style: style) }
    }
}

struct LicensesView: View {
    private static let text: String = {
        guard let url = Bundle.main.url(forResource: "Licences", withExtension: "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8) else { return "" }
        return text
    }()

    var body: some View {
        // Un NSTextView : ce texte est trop long pour une vue Text.
        LongText(text: Self.text).frame(minWidth: 560, minHeight: 420)
    }
}

private struct LongText: NSViewRepresentable {
    let text: String

    func makeNSView(context: Context) -> NSScrollView {
        let scroll = NSTextView.scrollableTextView()
        guard let view = scroll.documentView as? NSTextView else { return scroll }
        view.string = text
        view.isEditable = false
        view.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
        view.textColor = .labelColor
        view.textContainerInset = NSSize(width: 16, height: 16)
        return scroll
    }

    func updateNSView(_ view: NSScrollView, context: Context) {}
}
