import SwiftUI

struct MainView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.appStyle) private var style
    @State private var isTargeted = false

    var body: some View {
        @Bindable var model = model
        content
            .frame(maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)
            .safeAreaInset(edge: .bottom, spacing: 0) { OperationsView().frame(maxWidth: .infinity) }
            .frame(minWidth: 760, minHeight: 520)
            .animation(.snappy, value: model.operations.map(\.id))
            .dropDestination(for: URL.self) { urls, _ in
                model.receive(urls)
                return !urls.isEmpty
            } isTargeted: { isTargeted = $0 }
            .sheet(item: Binding(get: { model.passwordRequest }, set: { if $0 == nil { model.passwordRequest?.answer(nil) } })) {
                PasswordSheet(request: $0).id($0.id)
            }
            .alert(model.failure?.title ?? "", isPresented: Binding(get: { model.failure != nil }, set: { if !$0 { model.failure = nil } }),
                   presenting: model.failure) { _ in
                Button("OK") {}
            } message: { Text($0.error.localizedDescription) }
    }

    @ViewBuilder
    private var content: some View {
        switch model.screen {
        case .home:
            HomeView(isTargeted: isTargeted)
                .containerBackground(for: .window) { Backdrop(style: style) }
                .navigationTitle("RARAR")
                .toolbar(removing: .title)
        case .opening(let url):
            VStack(spacing: 14) {
                ProgressView()
                Text("Ouverture de \(url.lastPathComponent)…").foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .navigationTitle(url.lastPathComponent)
        case .archive(let archive):
            ArchiveView(model: archive).id(archive.id)
        case .compose(let compose):
            ComposeView(model: compose)
                .containerBackground(for: .window) { Backdrop(style: style) }
        }
    }
}
