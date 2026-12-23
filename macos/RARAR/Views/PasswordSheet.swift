import SwiftUI

struct PasswordSheet: View {
    let request: AppModel.PasswordRequest
    @State private var password = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        VStack(spacing: 18) {
            Image(systemName: "lock.fill")
                .font(.system(size: 34))
                .foregroundStyle(.tint)
                .accessibilityHidden(true)
            VStack(spacing: 6) {
                Text("Mot de passe nécessaire").font(.title3.weight(.semibold))
                Text("« \(request.name) » est protégée.")
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
            }
            VStack(alignment: .leading, spacing: 6) {
                SecureField("Mot de passe", text: $password)
                    .textFieldStyle(.roundedBorder)
                    .controlSize(.large)
                    .focused($isFocused)
                    .onSubmit(submit)
                if request.isRetry {
                    Label("Mot de passe incorrect", systemImage: "exclamationmark.circle.fill")
                        .font(.callout)
                        .foregroundStyle(.red)
                }
            }
            HStack {
                Button("Annuler", role: .cancel) { request.answer(nil) }
                    .keyboardShortcut(.cancelAction)
                Spacer()
                Button("Déverrouiller", action: submit)
                    .keyboardShortcut(.defaultAction)
                    .disabled(password.isEmpty)
            }
            .controlSize(.large)
        }
        .padding(24)
        .frame(width: 340)
        .onAppear { isFocused = true }
    }

    private func submit() {
        guard !password.isEmpty else { return }
        request.answer(password)
    }
}
