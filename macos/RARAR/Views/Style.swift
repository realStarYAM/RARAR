import SwiftUI

/// Un des 25 styles, décrits dans `rarar-core/src/themes.rs`.
nonisolated struct AppStyle: Decodable, Sendable, Equatable, Identifiable {
    enum Material: String, Decodable, Sendable { case solid, mica, acrylic }
    enum Controls: String, Decodable, Sendable { case flat, fluent, glass, bevel, gloss, tonal, neon }
    enum Shadow: String, Decodable, Sendable { case none, soft, deep, glow }

    var id: String
    var name: String
    var dark: Bool
    var background: [String]
    var surface: String
    var text: String
    var secondary: String
    var accent: String
    var onAccent: String
    var link: String
    var signature: [String]
    var radius: Double
    var material: Material
    var opacity: Double
    var controls: Controls
    var controlRadius: Double
    var border: String
    var cardOpacity: Double
    var shadow: Shadow
    var motion: Double
}

extension AppStyle {
    /// L'accent, éloigné de la couleur du texte posé dessus : un dégradé ne peut que mieux se lire.
    var deepAccent: Color { Color(hex: accent).mix(with: onAccent == "#FFFFFF" ? .black : .white, by: 0.22) }

    func backdrop(opacity: Double = 1) -> LinearGradient {
        LinearGradient(colors: background.map { Color(hex: $0).opacity(opacity) }, startPoint: .topLeading, endPoint: .bottomTrailing)
    }
}

nonisolated extension Color {
    /// « #RRVVBB », comme dans le moteur.
    init(hex: String) {
        let n = UInt32(hex.dropFirst(), radix: 16) ?? 0
        self.init(red: Double(n >> 16 & 255) / 255, green: Double(n >> 8 & 255) / 255, blue: Double(n & 255) / 255)
    }
}

extension EnvironmentValues {
    /// Le style choisi. Aucun : l'apparence normale de macOS.
    @Entry var appStyle: AppStyle?
    /// Transparences, ombres, lueurs et animations des styles.
    @Entry var styleEffects = true
}

/// Habille une fenêtre entière, aussitôt le réglage changé. Les préférences d'accessibilité de macOS passent avant.
private struct Styled: ViewModifier {
    @AppStorage(Preferences.style) private var id = ""
    @AppStorage(Preferences.effects) private var effects = true
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var style: AppStyle? { contrast == .increased ? nil : Engine.styles.first { $0.id == id } }
    /// Un style sans effets coupe toutes les animations de la fenêtre, pas seulement celles de ses boutons.
    private var isStill: Bool { style.map { !effects || reduceMotion || $0.motion == 0 } ?? false }

    func body(content: Content) -> some View {
        Group {
            if let style {
                content
                    .tint(Color(hex: style.accent))
                    .foregroundStyle(Color(hex: style.text), Color(hex: style.secondary), Color(hex: style.secondary))
            } else {
                content
            }
        }
        .environment(\.appStyle, style)
        .environment(\.styleEffects, effects && !reduceTransparency)
        .preferredColorScheme(style.map { $0.dark ? .dark : .light })
        .transaction { [isStill] in
            guard isStill else { return }
            $0.animation = nil
            $0.disablesAnimations = true
        }
    }
}

/// Une carte : le verre de macOS, ou la surface du style.
private struct Card: ViewModifier {
    @Environment(\.appStyle) private var style
    @Environment(\.styleEffects) private var effects
    let radius: Double
    let isTargeted: Bool

    func body(content: Content) -> some View {
        if let style {
            let shape = RoundedRectangle(cornerRadius: style.radius)
            let surface = Color(hex: style.surface)
            if style.controls == .glass, effects {
                content
                    .glassEffect(.regular.tint(surface.opacity(style.cardOpacity / 100)), in: shape)
                    .modifier(CardShadow(style: style))
            } else {
                content
                    .background {
                        shape.fill(surface.opacity(effects ? style.cardOpacity / 100 : 1))
                            .modifier(CardShadow(style: style))
                    }
                    .overlay { shape.strokeBorder(Color(hex: isTargeted ? style.accent : style.border)).allowsHitTesting(false) }
            }
        } else {
            content.glassEffect(isTargeted ? .regular.tint(.accentColor.opacity(0.18)) : .regular, in: .rect(cornerRadius: radius))
        }
    }
}

private struct CardShadow: ViewModifier {
    @Environment(\.styleEffects) private var effects
    let style: AppStyle

    func body(content: Content) -> some View {
        switch effects ? style.shadow : .none {
        case .none: content
        case .soft: content.shadow(color: .black.opacity(0.13), radius: 7, y: 3)
        case .deep: content.shadow(color: .black.opacity(0.24), radius: 18, y: 12)
        case .glow: content.shadow(color: Color(hex: style.accent).opacity(0.35), radius: 13)
        }
    }
}

/// Les boutons d'un style. Sans style, ceux de macOS.
private struct StyledButton: ViewModifier {
    @Environment(\.appStyle) private var style
    let isProminent: Bool

    func body(content: Content) -> some View {
        if let style {
            content.buttonStyle(ShapedButtonStyle(style: style, isProminent: isProminent))
        } else if isProminent {
            content.buttonStyle(.glassProminent)
        } else {
            content.buttonStyle(.glass)
        }
    }
}

private struct ShapedButtonStyle: ButtonStyle {
    let style: AppStyle
    let isProminent: Bool

    func makeBody(configuration: Configuration) -> some View {
        Face(style: style, isProminent: isProminent, configuration: configuration)
    }

    private struct Face: View {
        @Environment(\.isEnabled) private var isEnabled
        @Environment(\.controlSize) private var size
        @Environment(\.styleEffects) private var effects
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        @State private var isHovered = false
        let style: AppStyle
        let isProminent: Bool
        let configuration: Configuration

        private var text: Color { Color(hex: isProminent ? style.onAccent : style.controls == .neon ? style.link : style.text) }
        private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: min(style.controlRadius, 18)) }

        var body: some View {
            configuration.label
                .foregroundStyle(text)
                .padding(.horizontal, size == .extraLarge ? 16 : 12)
                .padding(.vertical, size == .extraLarge ? 10 : 6)
                .background(fill, in: shape)
                .overlay { edge.allowsHitTesting(false) }
                .brightness(isHovered && isEnabled ? (style.dark ? 0.06 : -0.04) : 0)
                .scaleEffect(configuration.isPressed && style.controls != .bevel && effects && !reduceMotion ? 0.97 : 1)
                .opacity(isEnabled ? 1 : 0.45)
                .contentShape(shape)
                .animation(effects && !reduceMotion && style.motion > 0 ? .easeOut(duration: style.motion / 1000) : nil, value: configuration.isPressed)
                .onHover { isHovered = $0 }
        }

        private var fill: LinearGradient {
            let accent = Color(hex: style.accent), surface = Color(hex: style.surface), ink = Color(hex: style.text)
            let back = Color(hex: style.background[1])
            let colors: [Gradient.Stop] = switch style.controls {
            case .bevel: even(isProminent ? accent : Color(hex: "#C0C0C0"))
            case .gloss where isProminent:
                [.init(color: accent, location: 0), .init(color: accent.mix(with: style.deepAccent, by: 0.35), location: 0.49),
                 .init(color: style.deepAccent, location: 0.5), .init(color: accent, location: 1)]
            case .gloss:
                [.init(color: surface, location: 0), .init(color: surface.mix(with: back, by: 0.45), location: 0.49),
                 .init(color: surface.mix(with: back, by: 0.9), location: 0.5), .init(color: surface, location: 1)]
            case .glass where isProminent: [.init(color: accent, location: 0), .init(color: style.deepAccent, location: 1)]
            case .glass:
                [.init(color: style.dark ? .white.opacity(0.20) : .white.opacity(0.75), location: 0),
                 .init(color: style.dark ? ink.opacity(0.07) : surface.mix(with: ink, by: 0.07), location: 0.55),
                 .init(color: style.dark ? ink.opacity(0.10) : surface.mix(with: ink, by: 0.10), location: 1)]
            case _ where isProminent: even(accent)
            case .tonal: even(surface.mix(with: accent, by: 0.16))
            case .neon: even(accent.opacity(0.08))
            case .flat, .fluent: even(ink.opacity(0.08))
            }
            return LinearGradient(stops: colors, startPoint: .top, endPoint: .bottom)
        }

        private func even(_ color: Color) -> [Gradient.Stop] { [.init(color: color, location: 0), .init(color: color, location: 1)] }

        @ViewBuilder
        private var edge: some View {
            switch style.controls {
            case .flat, .tonal: EmptyView()
            case .bevel:
                let light = Color.white, dark = Color(hex: "#404040")
                let isDown = configuration.isPressed
                shape.strokeBorder(LinearGradient(stops: [
                    .init(color: isDown ? dark : light, location: 0), .init(color: isDown ? dark : light, location: 0.5),
                    .init(color: isDown ? light : dark, location: 0.5), .init(color: isDown ? light : dark, location: 1),
                ], startPoint: .top, endPoint: .bottom), lineWidth: 2)
            case .glass:
                shape.strokeBorder(LinearGradient(colors: [.white.opacity(style.dark ? 0.45 : 0.95), Color(hex: style.border).opacity(0.5)],
                                                  startPoint: .top, endPoint: .bottom))
            case .neon: shape.strokeBorder(Color(hex: style.accent).opacity(isHovered ? 1 : 0.75))
            case .fluent, .gloss: shape.strokeBorder(Color(hex: style.border))
            }
        }
    }
}

/// Le contenu d'une archive : le fond du style passe derrière la liste.
private struct StyledList: ViewModifier {
    @Environment(\.appStyle) private var style

    func body(content: Content) -> some View {
        if style != nil {
            content.scrollContentBackground(.hidden).containerBackground(for: .window) { Backdrop(style: style) }
        } else {
            content
        }
    }
}

extension View {
    /// À poser une fois, sur le contenu de chaque fenêtre.
    func styled() -> some View { modifier(Styled()) }
    func card(cornerRadius: Double, isTargeted: Bool = false) -> some View { modifier(Card(radius: cornerRadius, isTargeted: isTargeted)) }
    func styledButton(prominent: Bool = false) -> some View { modifier(StyledButton(isProminent: prominent)) }
    func styledList() -> some View { modifier(StyledList()) }
}

/// La matière floutée de macOS, qui laisse deviner ce qu'il y a derrière la fenêtre.
struct WindowMaterial: NSViewRepresentable {
    let material: NSVisualEffectView.Material

    func makeNSView(context: Context) -> NSVisualEffectView {
        let view = NSVisualEffectView()
        view.blendingMode = .behindWindow
        return view
    }

    func updateNSView(_ view: NSVisualEffectView, context: Context) { view.material = material }
}

/// Le choix du style : un clic l'applique aussitôt à toutes les fenêtres.
struct StyleGallery: View {
    @AppStorage(Preferences.style) private var id = ""

    var body: some View {
        ScrollView {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 10)], spacing: 12) {
                tile("", "Classique") {
                    Image(systemName: "paintpalette").font(.system(size: 28)).foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(.quaternary, in: .rect(cornerRadius: 10))
                }
                ForEach(Engine.styles) { style in tile(style.id, style.name) { StylePreview(style: style) } }
            }
            .padding(4)
        }
        .frame(height: 260)
    }

    private func tile(_ value: String, _ name: String, @ViewBuilder picture: () -> some View) -> some View {
        Button { id = value } label: {
            VStack(spacing: 5) {
                picture()
                    .frame(height: 62)
                    .padding(3)
                    .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(.tint, lineWidth: 2).opacity(id == value ? 1 : 0) }
                Text(name).font(.caption).lineLimit(1)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(name)
        .accessibilityAddTraits(id == value ? .isSelected : [])
    }
}

/// Une petite fenêtre dessinée avec le style, pour le choisir d'un coup d'œil.
private struct StylePreview: View {
    let style: AppStyle

    var body: some View {
        let card = RoundedRectangle(cornerRadius: style.radius / 2)
        VStack(alignment: .leading, spacing: 5) {
            Capsule().fill(Color(hex: style.text)).frame(width: 46, height: 4)
            Capsule().fill(Color(hex: style.secondary)).frame(width: 32, height: 4)
            HStack(spacing: 6) {
                RoundedRectangle(cornerRadius: min(style.controlRadius / 2, 5)).fill(Color(hex: style.accent)).frame(width: 26, height: 10)
                Capsule().fill(LinearGradient(colors: style.signature.map { Color(hex: $0) }, startPoint: .leading, endPoint: .trailing))
                    .frame(width: 26, height: 4)
            }
        }
        .padding(8)
        .background(Color(hex: style.surface).opacity(style.cardOpacity / 100), in: card)
        .overlay { card.strokeBorder(Color(hex: style.border)) }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(style.backdrop(), in: .rect(cornerRadius: 10))
        .accessibilityHidden(true)
    }
}
