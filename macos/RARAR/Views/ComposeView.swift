import SwiftUI

struct ComposeView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.appStyle) private var style
    @Environment(\.styleEffects) private var effects
    @Bindable var model: ComposeModel
    @State private var selection: Set<URL> = []

    var body: some View {
        HStack(alignment: .top, spacing: 16) {
            contents
            ScrollView { options.padding(.vertical, 16) }
                .scrollBounceBehavior(.basedOnSize)
                .scrollIndicators(.never)
                .scrollEdgeEffectHidden(true, for: .all)
                .frame(width: 320)
        }
        .padding(.horizontal, 16)
        .navigationTitle("Nouvelle archive")
        .navigationSubtitle(subtitle)
        .toolbar {
            ToolbarItem(placement: .navigation) {
                Button("Accueil", systemImage: "chevron.backward") { app.goHome() }
                    .help("Revenir à l’accueil sans rien créer")
            }
            ToolbarItem(placement: .primaryAction) {
                Button("Ajouter", systemImage: "plus") { app.chooseFiles(archivesOnly: false) }
                    .help("Ajouter des fichiers ou des dossiers")
            }
        }
    }

    private var listFill: AnyShapeStyle {
        guard let style else { return AnyShapeStyle(.background.opacity(0.55)) }
        return AnyShapeStyle(Color(hex: style.surface).opacity(effects ? style.cardOpacity / 100 : 1))
    }

    private var subtitle: String {
        let count = Phrase.count(Int64(model.inputs.count), "élément", "éléments")
        guard let total = model.totalSize else { return "\(count)  ·  calcul de la taille…" }
        return "\(count)  ·  \(total.asFileSize)"
    }

    private var contents: some View {
        List(selection: $selection) {
            ForEach(model.inputs) { input in
                HStack(spacing: 10) {
                    Image(nsImage: NSWorkspace.shared.icon(forFile: input.url.path)).resizable().frame(width: 28, height: 28)
                        .accessibilityHidden(true)
                    Text(input.url.lastPathComponent).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Text(input.size?.asFileSize ?? "…").foregroundStyle(.secondary).monospacedDigit()
                    Button("Retirer \(input.url.lastPathComponent)", systemImage: "minus.circle") { model.remove([input.url]) }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                        .help("Retirer de l’archive")
                }
                .padding(.vertical, 3)
                .help(input.url.path)
            }
        }
        .listStyle(.inset)
        .scrollContentBackground(.hidden)
        .onDeleteCommand { model.remove(selection) }
        .overlay {
            if model.inputs.isEmpty {
                ContentUnavailableView("Aucun fichier", systemImage: "tray.and.arrow.down",
                                       description: Text("Déposer ici ce qui doit aller dans l’archive."))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(listFill, in: .rect(cornerRadius: 20))
        .clipShape(.rect(cornerRadius: 20))
        .padding(.vertical, 16)
    }

    private var options: some View {
        VStack(alignment: .leading, spacing: 18) {
            field("Nom") {
                TextField("Nom de l’archive", text: $model.name).textFieldStyle(.roundedBorder).labelsHidden()
            }
            field("Format") {
                Picker("Format", selection: $model.format) {
                    Text("ZIP").tag(ArchiveFormat.zip)
                    Text("7z").tag(ArchiveFormat.sevenZ)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                hint(model.format == .zip ? "S’ouvre partout, sans rien installer." : "Plus compact, mais plus lent à créer.")
            }
            field("Compression") {
                Picker("Compression", selection: $model.level) {
                    ForEach(CompressionLevel.allCases) { Text($0.label).tag($0) }
                }
                .labelsHidden()
            }
            encryption
            field("Destination") {
                Button { chooseDestination() } label: {
                    HStack {
                        Image(nsImage: NSWorkspace.shared.icon(forFile: model.folder.path)).resizable().frame(width: 18, height: 18)
                        Text(FileManager.default.displayName(atPath: model.folder.path)).lineLimit(1).truncationMode(.middle)
                        Spacer()
                        Text("Changer").foregroundStyle(.secondary)
                    }
                }
                .help(model.folder.path)
                .accessibilityLabel("Destination : \(model.folder.lastPathComponent). Changer")
            }
            VStack(spacing: 8) {
                Button { app.create(model) } label: { Text("Compresser").frame(maxWidth: .infinity) }
                    .styledButton(prominent: true)
                    .controlSize(.extraLarge)
                    .keyboardShortcut(.defaultAction)
                    .disabled(model.problem != nil)
                if let problem = model.problem { hint(problem).frame(maxWidth: .infinity) }
            }
        }
        .controlSize(.large)
        .padding(20)
        .card(cornerRadius: 26)
        .animation(.snappy, value: model.encrypts)
    }

    private var encryption: some View {
        VStack(alignment: .leading, spacing: 8) {
            Toggle(isOn: $model.encrypts) { Text("Protéger par mot de passe").fontWeight(.medium) }
                .toggleStyle(.switch)
                .controlSize(.regular)
            if model.encrypts {
                SecureField("Mot de passe", text: $model.password).textFieldStyle(.roundedBorder)
                SecureField("Confirmer", text: $model.confirmation).textFieldStyle(.roundedBorder)
                hint(model.format == .zip
                     ? "Chiffrement AES-256. Dans un ZIP, les noms des fichiers restent visibles."
                     : "Chiffrement AES-256, noms des fichiers compris.")
            }
        }
    }

    private func field(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).fontWeight(.medium)
            content()
        }
    }

    private func hint(_ text: String) -> some View {
        Text(text).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }

    private func chooseDestination() {
        if let folder = app.chooseFolder(prompt: "Choisir", message: "Où enregistrer l’archive ?", startingAt: model.folder) {
            model.folder = folder
        }
    }
}
