import SwiftUI

/// Couleurs relevées dans le logo.
extension Color {
    static let ice = Color(red: 0.62, green: 0.91, blue: 0.97)
    static let cyanGlow = Color(red: 0.35, green: 0.78, blue: 0.91)
    static let indigoGlow = Color(red: 0.23, green: 0.31, blue: 0.88)
    static let navy = Color(red: 0.047, green: 0.024, blue: 0.255)
}

/// Fond de la fenêtre : un dégradé discret, qui donne au verre quelque chose à réfracter.
struct Backdrop: View {
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    var body: some View {
        if reduceTransparency {
            Color(nsColor: .windowBackgroundColor).ignoresSafeArea()
        } else {
            MeshGradient(width: 3, height: 3, points: [
                [0, 0], [0.5, 0], [1, 0],
                [0, 0.5], [0.45, 0.42], [1, 0.55],
                [0, 1], [0.55, 1], [1, 1],
            ], colors: scheme == .dark ? dark : light)
            .ignoresSafeArea()
        }
    }

    private var light: [Color] {
        let base = Color(red: 0.95, green: 0.965, blue: 0.99)
        return [
            base, .ice.mix(with: base, by: 0.55), base,
            .indigoGlow.mix(with: base, by: 0.80), base, .cyanGlow.mix(with: base, by: 0.62),
            base, .indigoGlow.mix(with: base, by: 0.86), .ice.mix(with: base, by: 0.4),
        ]
    }

    private var dark: [Color] {
        let base = Color(red: 0.035, green: 0.03, blue: 0.11)
        return [
            base, .navy, .indigoGlow.mix(with: base, by: 0.72),
            .indigoGlow.mix(with: base, by: 0.62), .navy, base,
            base, .cyanGlow.mix(with: base, by: 0.76), .navy,
        ]
    }
}

/// La signature de RARAR : une compression avance des deux bords vers le centre, comme les
/// flèches du logo ; une extraction s'ouvre du centre vers les bords.
struct SignatureProgress: View {
    let kind: Operation.Kind
    /// Entre 0 et 1, `nil` si le total est inconnu.
    let value: Double?
    var isPaused = false

    var body: some View {
        if let value {
            GeometryReader { geometry in
                let half = geometry.size.width / 2 * min(max(value, 0), 1)
                ZStack {
                    Capsule().fill(.quaternary)
                    switch kind {
                    case .create:
                        HStack(spacing: 0) {
                            fill(from: .leading).frame(width: half).clipShape(.capsule)
                            Spacer(minLength: 0)
                            fill(from: .trailing).frame(width: half).clipShape(.capsule)
                        }
                    case .extract:
                        HStack(spacing: 0) {
                            fill(from: .trailing).frame(width: half)
                            fill(from: .leading).frame(width: half)
                        }
                        .clipShape(.capsule)
                    case .test:
                        HStack(spacing: 0) {
                            fill(from: .leading).frame(width: half * 2).clipShape(.capsule)
                            Spacer(minLength: 0)
                        }
                    }
                }
                .clipShape(.capsule)
            }
            .frame(height: 6)
            .saturation(isPaused ? 0.2 : 1)
            .animation(.linear(duration: 0.15), value: value)
        } else {
            ProgressView().progressViewStyle(.linear)
        }
    }

    private func fill(from edge: UnitPoint) -> some View {
        LinearGradient(colors: [.indigoGlow, .cyanGlow], startPoint: edge, endPoint: edge == .leading ? .trailing : .leading)
    }
}
