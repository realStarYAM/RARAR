import SwiftUI

struct SettingsView: View {
    @AppStorage(Preferences.revealWhenDone) private var revealWhenDone = true
    @AppStorage(Preferences.extractOnOpen) private var extractOnOpen = false
    @AppStorage(Preferences.excludeJunk) private var excludeJunk = true
    @AppStorage(Preferences.effects) private var effects = true

    var body: some View {
        Form {
            Section("Style") {
                StyleGallery()
                Toggle(isOn: $effects) {
                    Text("Effets visuels")
                    Text("Transparences, ombres, lueurs et animations des styles.")
                }
            }
            Section("Extraction") {
                Picker("Ouvrir une archive depuis le Finder", selection: $extractOnOpen) {
                    Text("Montre son contenu").tag(false)
                    Text("L’extrait aussitôt").tag(true)
                }
                Text("RARAR n’écrase jamais rien : si un élément existe déjà, le nouveau est numéroté.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            Section("Compression") {
                Toggle("Écarter les fichiers invisibles du système, comme .DS_Store", isOn: $excludeJunk)
            }
            Section("À la fin") {
                Toggle("Afficher le résultat dans le Finder", isOn: $revealWhenDone)
            }
        }
        .formStyle(.grouped)
        .frame(width: 500)
        .fixedSize(horizontal: false, vertical: true)
    }
}
