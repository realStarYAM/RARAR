import QuickLook
import SwiftUI
import UniformTypeIdentifiers

struct ArchiveView: View {
    @Environment(AppModel.self) private var app
    @Bindable var model: ArchiveModel
    @AppStorage(Preferences.showPreview) private var showPreview = true
    @State private var preview = PreviewLoader()
    @State private var quickLook: URL?
    @FocusState private var isTableFocused: Bool

    private var selectedItem: ArchiveItem? { model.selection.count == 1 ? model.item(model.selection.first) : nil }

    var body: some View {
        table
            .styledList()
            .safeAreaInset(edge: .bottom, spacing: 0) { PathBar(model: model) }
            .inspector(isPresented: $showPreview) {
                PreviewPane(item: selectedItem, selectionCount: model.selection.count, model: model, preview: preview)
                    .inspectorColumnWidth(min: 220, ideal: 290, max: 460)
            }
            .searchable(text: $model.search, placement: .toolbar, prompt: model.searchPrompt)
            .navigationTitle(model.name)
            .navigationSubtitle(model.summary)
            .toolbar { toolbar }
            .quickLookPreview($quickLook)
            .onChange(of: PreviewKey(id: selectedItem?.id, unlocked: model.password != nil, visible: showPreview), initial: true) {
                if showPreview { preview.show(selectedItem, in: model) }
            }
            .onChange(of: preview.state) {
                // Garde le Coup d'œil plein écran à jour quand la sélection change.
                if quickLook != nil, case .ready(let url) = preview.state { quickLook = url }
            }
            .onAppear { isTableFocused = true }
    }

    private struct PreviewKey: Equatable { var id: String?; var unlocked: Bool; var visible: Bool }

    private var table: some View {
        Table(of: ArchiveItem.self, selection: $model.selection, sortOrder: $model.sortOrder) {
            TableColumn("Nom", value: \.name, comparator: .localizedStandard) { item in
                NameCell(item: item, location: model.isSearching ? item.parent : nil)
            }
            .width(min: 180, ideal: 320)
            TableColumn("Taille", value: \.sortSize) { item in
                Text(item.size?.asFileSize ?? "—").foregroundStyle(.secondary).monospacedDigit()
            }
            .width(min: 60, ideal: 80)
            TableColumn("Compressé", value: \.sortPackedSize) { item in
                Text(item.packedSize?.asFileSize ?? "—").foregroundStyle(.secondary).monospacedDigit()
            }
            .width(min: 60, ideal: 85)
            TableColumn("Modifié", value: \.sortDate) { item in
                Text(item.modified?.formatted(date: .abbreviated, time: .shortened) ?? "—").foregroundStyle(.secondary)
            }
            .width(min: 90, ideal: 150)
        } rows: {
            ForEach(model.rows) { item in
                TableRow(item).itemProvider { DragOut.provider(for: item, in: model) }
            }
        }
        .contextMenu(forSelectionType: String.self) { ids in
            menu(for: ids)
        } primaryAction: { ids in
            openItems(ids)
        }
        .focused($isTableFocused)
        .onKeyPress(.space) { toggleQuickLook() ? .handled : .ignored }
        .overlay {
            if model.rows.isEmpty {
                if model.isSearching { ContentUnavailableView.search(text: model.search) }
                else { ContentUnavailableView("Dossier vide", systemImage: "folder") }
            }
        }
    }

    @ViewBuilder
    private func menu(for ids: Set<String>) -> some View {
        if !ids.isEmpty {
            if ids.count == 1, model.item(ids.first)?.isFolder == true {
                Button("Ouvrir", systemImage: "folder") { openItems(ids) }
            }
            Button("Extraire", systemImage: "arrow.up.left.and.arrow.down.right") {
                app.extract(model.url, entries: ids.sorted(), from: model)
            }
            Button("Extraire vers…", systemImage: "folder.badge.plus") {
                app.extractChoosingFolder(model, entries: ids.sorted())
            }
            Divider()
            Button("Copier le chemin", systemImage: "document.on.document") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(ids.sorted().joined(separator: "\n"), forType: .string)
            }
        }
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .navigation) {
            Button(model.folder.isEmpty ? "Accueil" : "Dossier parent", systemImage: "chevron.backward") {
                model.folder.isEmpty ? app.goHome() : model.goUp()
            }
            .help(model.folder.isEmpty ? "Fermer l’archive" : "Remonter d’un dossier")
        }
        ToolbarItemGroup(placement: .primaryAction) {
            if model.listing.hasEncryptedEntries, model.password == nil {
                Button("Déverrouiller", systemImage: "lock") { app.unlock(model) }.help("Donner le mot de passe")
            }
            Button("Vérifier", systemImage: "checkmark.shield") { app.test(model.url, from: model) }
                .help("Vérifier que l’archive n’est pas endommagée")
        }
        ToolbarSpacer(.fixed, placement: .primaryAction)
        ToolbarItem(placement: .primaryAction) { extractMenu }
        ToolbarSpacer(.fixed, placement: .primaryAction)
        ToolbarItem(placement: .primaryAction) {
            Button("Aperçu", systemImage: "sidebar.trailing") { showPreview.toggle() }
                .help(showPreview ? "Masquer l’aperçu" : "Afficher l’aperçu")
        }
    }

    private var extractMenu: some View {
        let entries = model.selection.sorted()
        return Menu {
            Button("Tout extraire ici", systemImage: "arrow.up.left.and.arrow.down.right") { app.extract(model.url, from: model) }
            Button("Tout extraire vers…", systemImage: "folder.badge.plus") { app.extractChoosingFolder(model) }
            if !entries.isEmpty {
                Divider()
                Button("Extraire la sélection ici") { app.extract(model.url, entries: entries, from: model) }
                Button("Extraire la sélection vers…") { app.extractChoosingFolder(model, entries: entries) }
            }
        } label: {
            Label("Extraire", systemImage: "arrow.up.left.and.arrow.down.right").labelStyle(.titleAndIcon)
        } primaryAction: {
            app.extract(model.url, from: model)
        }
        .buttonStyle(.glassProminent)
        .help("Tout extraire à côté de l’archive")
    }

    private func openItems(_ ids: Set<String>) {
        guard ids.count == 1, let item = model.item(ids.first) else { return }
        if item.isFolder { model.enter(item.id) } else { _ = toggleQuickLook() }
    }

    /// Coup d'œil en grand, comme avec la barre d'espace dans le Finder.
    private func toggleQuickLook() -> Bool {
        if quickLook != nil { quickLook = nil; return true }
        guard let item = selectedItem, !item.isFolder else { return false }
        if case .ready(let url) = preview.state { quickLook = url; return true }
        if item.encrypted, model.password == nil { app.unlock(model); return true }
        Task {
            preview.show(item, in: model, force: true)
            while selectedItem?.id == item.id {
                try? await Task.sleep(for: .milliseconds(50))
                if case .ready(let url) = preview.state { quickLook = url; return }
                if case .failed = preview.state { return }
            }
        }
        return true
    }
}

private struct NameCell: View {
    let item: ArchiveItem
    let location: String?

    var body: some View {
        HStack(spacing: 8) {
            Image(nsImage: FileIcons.icon(for: item)).resizable().frame(width: 18, height: 18).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 0) {
                Text(item.name).lineLimit(1).truncationMode(.middle)
                if let location, !location.isEmpty {
                    Text(location).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.head)
                }
            }
            if item.encrypted {
                Image(systemName: "lock.fill").font(.caption).foregroundStyle(.tertiary).accessibilityLabel("Chiffré")
            }
        }
    }
}

/// Icônes du Finder, une par type de fichier.
enum FileIcons {
    private static var cache: [String: NSImage] = [:]

    static func icon(for item: ArchiveItem) -> NSImage {
        let key = item.isFolder ? "/" : item.isLink ? "@" : item.fileExtension
        if let icon = cache[key] { return icon }
        let icon = NSWorkspace.shared.icon(for: item.contentType)
        cache[key] = icon
        return icon
    }
}

/// Chemin du dossier affiché, cliquable à chaque niveau.
private struct PathBar: View {
    let model: ArchiveModel

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 4) {
                ForEach(Array(model.pathComponents.enumerated()), id: \.element.path) { index, part in
                    if index > 0 {
                        Image(systemName: "chevron.compact.right").foregroundStyle(.tertiary).accessibilityHidden(true)
                    }
                    Button { model.enter(part.path) } label: {
                        Label(part.name, systemImage: index == 0 ? "archivebox" : "folder")
                    }
                    .buttonStyle(.borderless)
                    .foregroundStyle(part.path == model.folder ? .primary : .secondary)
                }
            }
            .font(.callout)
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
        }
        .scrollIndicators(.never)
        .background(.bar)
    }
}
