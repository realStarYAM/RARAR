//! Les thèmes de RARAR, communs à Windows, macOS et Linux.
//!
//! Chaque app les dessine avec les outils de son système. Les couleurs s'écrivent « #RRVVBB ».
//! Certains thèmes s'inspirent d'autres systèmes ; ils n'en reprennent aucune image ni aucun code.

use serde::Serialize;

/// Matière demandée à la fenêtre, là où le système sait la dessiner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    Solid,
    Mica,
    Acrylic,
}

/// Forme des boutons, des menus et des champs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Controls {
    /// Aplat sans bordure, comme Adwaita.
    Flat,
    /// Filet fin, plus marqué en bas, comme Fluent.
    Fluent,
    /// Verre : fond translucide et reflet en haut.
    Glass,
    /// Relief des années 90 : arêtes claires et sombres.
    Bevel,
    /// Dégradé brillant, coupé au milieu.
    Gloss,
    /// Aplat teinté par l'accent, comme Material.
    Tonal,
    /// Contour lumineux.
    Neon,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shadow {
    None,
    Soft,
    Deep,
    /// Lueur de la couleur d'accent.
    Glow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    /// Enregistré dans les réglages : ne jamais le changer.
    pub id: &'static str,
    pub name: &'static str,
    pub dark: bool,
    /// Dégradé du fond de la fenêtre, du coin haut gauche au coin bas droit.
    pub background: [&'static str; 3],
    /// Cartes, listes et menus.
    pub surface: &'static str,
    pub text: &'static str,
    pub secondary: &'static str,
    /// Boutons principaux et sélection, et le texte posé dessus.
    pub accent: &'static str,
    pub on_accent: &'static str,
    /// L'accent, ajusté pour rester lisible comme texte ou comme icône.
    pub link: &'static str,
    /// Barre de progression.
    pub signature: [&'static str; 2],
    /// Arrondi des cartes, en points.
    pub radius: u8,
    pub material: Material,
    /// Part du fond peinte par-dessus la matière, en pour cent.
    pub opacity: u8,
    pub controls: Controls,
    pub control_radius: u8,
    /// Contour des cartes, des menus et des boutons.
    pub border: &'static str,
    /// Opacité des cartes, en pour cent : le dégradé du fond transparaît.
    pub card_opacity: u8,
    pub shadow: Shadow,
    /// Durée des animations, en millisecondes. Zéro : aucune.
    pub motion: u16,
}

pub fn theme(id: &str) -> Option<&'static Theme> {
    THEMES.iter().find(|t| t.id == id)
}

pub static THEMES: [Theme; 25] = [
    Theme {
        id: "liquid-glass",
        name: "Liquid Glass",
        dark: false,
        background: ["#EAF4FB", "#D3E6F8", "#E9E3F8"],
        surface: "#FFFFFF",
        text: "#14202E",
        secondary: "#4A5868",
        accent: "#0A6FD6",
        on_accent: "#FFFFFF",
        link: "#0C63BD",
        signature: ["#3B82F6", "#22D3EE"],
        radius: 18,
        material: Material::Acrylic,
        opacity: 55,
        controls: Controls::Glass,
        control_radius: 20,
        border: "#FFFFFF",
        card_opacity: 62,
        shadow: Shadow::Deep,
        motion: 320,
    },
    Theme {
        id: "liquid-glass-dark",
        name: "Liquid Glass Dark",
        dark: true,
        background: ["#0B1220", "#13243C", "#1D1836"],
        surface: "#1B2740",
        text: "#F1F6FC",
        secondary: "#AEBBCB",
        accent: "#5AB0FF",
        on_accent: "#000000",
        link: "#5AB0FF",
        signature: ["#3B82F6", "#7DE3FF"],
        radius: 18,
        material: Material::Acrylic,
        opacity: 55,
        controls: Controls::Glass,
        control_radius: 20,
        border: "#4E596D",
        card_opacity: 58,
        shadow: Shadow::Deep,
        motion: 320,
    },
    Theme {
        id: "fluent-design",
        name: "Fluent Design",
        dark: false,
        background: ["#F3F3F3", "#EAF0F8", "#F3F3F3"],
        surface: "#FFFFFF",
        text: "#1B1B1B",
        secondary: "#5A5A5A",
        accent: "#005FB8",
        on_accent: "#FFFFFF",
        link: "#005FB8",
        signature: ["#005FB8", "#4CC2FF"],
        radius: 8,
        material: Material::Mica,
        opacity: 25,
        controls: Controls::Fluent,
        control_radius: 4,
        border: "#DDDDDD",
        card_opacity: 80,
        shadow: Shadow::Soft,
        motion: 170,
    },
    Theme {
        id: "mica",
        name: "Mica",
        dark: true,
        background: ["#202020", "#1E2733", "#202020"],
        surface: "#2D2D2D",
        text: "#FFFFFF",
        secondary: "#C5C5C5",
        accent: "#4CC2FF",
        on_accent: "#000000",
        link: "#4CC2FF",
        signature: ["#0078D4", "#4CC2FF"],
        radius: 8,
        material: Material::Mica,
        opacity: 20,
        controls: Controls::Fluent,
        control_radius: 4,
        border: "#4C4C4C",
        card_opacity: 75,
        shadow: Shadow::Soft,
        motion: 170,
    },
    Theme {
        id: "acrylic",
        name: "Acrylic",
        dark: false,
        background: ["#F1EEF6", "#D9E8F5", "#F6E9EE"],
        surface: "#FCFCFD",
        text: "#1B1B1F",
        secondary: "#55555E",
        accent: "#5B4FC7",
        on_accent: "#FFFFFF",
        link: "#5B4FC7",
        signature: ["#5B4FC7", "#3FB6E8"],
        radius: 8,
        material: Material::Acrylic,
        opacity: 50,
        controls: Controls::Fluent,
        control_radius: 4,
        border: "#DADADC",
        card_opacity: 62,
        shadow: Shadow::Soft,
        motion: 170,
    },
    Theme {
        id: "gnome",
        name: "GNOME / Adwaita",
        dark: false,
        background: ["#FAFAFA", "#F1F4F9", "#FAFAFA"],
        surface: "#FFFFFF",
        text: "#241F31",
        secondary: "#5E5C64",
        accent: "#1C71D8",
        on_accent: "#FFFFFF",
        link: "#1C6DD0",
        signature: ["#1C71D8", "#99C1F1"],
        radius: 12,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Flat,
        control_radius: 9,
        border: "#DEDDE0",
        card_opacity: 100,
        shadow: Shadow::Soft,
        motion: 200,
    },
    Theme {
        id: "aurora-glass",
        name: "Aurora Glass",
        dark: true,
        background: ["#07151A", "#0E3B3A", "#2A1B4A"],
        surface: "#173A3C",
        text: "#ECFFFA",
        secondary: "#A9CCC8",
        accent: "#4BE3B0",
        on_accent: "#000000",
        link: "#4BE3B0",
        signature: ["#4BE3B0", "#A78BFA"],
        radius: 16,
        material: Material::Acrylic,
        opacity: 75,
        controls: Controls::Glass,
        control_radius: 14,
        border: "#4A696A",
        card_opacity: 60,
        shadow: Shadow::Deep,
        motion: 320,
    },
    Theme {
        id: "windows-95",
        name: "Windows 95",
        dark: false,
        background: ["#C0C0C0", "#C0C0C0", "#C0C0C0"],
        surface: "#DFDFDF",
        text: "#000000",
        secondary: "#303030",
        accent: "#000080",
        on_accent: "#FFFFFF",
        link: "#000080",
        signature: ["#000080", "#1084D0"],
        radius: 0,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Bevel,
        control_radius: 0,
        border: "#808080",
        card_opacity: 100,
        shadow: Shadow::None,
        motion: 0,
    },
    Theme {
        id: "windows-xp",
        name: "Windows XP",
        dark: false,
        background: ["#ECE9D8", "#DCE6F7", "#ECE9D8"],
        surface: "#FFFFFF",
        text: "#0B1A3A",
        secondary: "#454B5C",
        accent: "#0A52D6",
        on_accent: "#FFFFFF",
        link: "#0A52D6",
        signature: ["#3C9A2E", "#7BD06A"],
        radius: 4,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Gloss,
        control_radius: 3,
        border: "#7F9DB9",
        card_opacity: 100,
        shadow: Shadow::Soft,
        motion: 100,
    },
    Theme {
        id: "windows-7-aero",
        name: "Windows 7 Aero",
        dark: false,
        background: ["#DCEBF9", "#BBD6EE", "#E4F1FB"],
        surface: "#F8FBFE",
        text: "#10243A",
        secondary: "#3F5468",
        accent: "#1A66A8",
        on_accent: "#FFFFFF",
        link: "#185C98",
        signature: ["#1A66A8", "#5FC0F0"],
        radius: 6,
        material: Material::Acrylic,
        opacity: 60,
        controls: Controls::Gloss,
        control_radius: 4,
        border: "#8FAFCB",
        card_opacity: 72,
        shadow: Shadow::Deep,
        motion: 200,
    },
    Theme {
        id: "macos-aqua",
        name: "macOS Aqua",
        dark: false,
        background: ["#EDEDED", "#DDE9F6", "#F6F6F6"],
        surface: "#FFFFFF",
        text: "#1A1A1A",
        secondary: "#555555",
        accent: "#1667D9",
        on_accent: "#FFFFFF",
        link: "#1663CF",
        signature: ["#2A7DE1", "#8FD0FF"],
        radius: 12,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Gloss,
        control_radius: 14,
        border: "#DDDDDD",
        card_opacity: 100,
        shadow: Shadow::Soft,
        motion: 250,
    },
    Theme {
        id: "ubuntu",
        name: "Ubuntu",
        dark: true,
        background: ["#2C001E", "#4A0F33", "#3B0A2A"],
        surface: "#4B1D3A",
        text: "#FFFFFF",
        secondary: "#DCC6D3",
        accent: "#E95420",
        on_accent: "#000000",
        link: "#ED764D",
        signature: ["#E95420", "#F5A97F"],
        radius: 10,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Flat,
        control_radius: 6,
        border: "#663F58",
        card_opacity: 100,
        shadow: Shadow::Soft,
        motion: 200,
    },
    Theme {
        id: "material-you",
        name: "Material You",
        dark: false,
        background: ["#FBF4FF", "#EFE3FB", "#FFF0F3"],
        surface: "#FFFFFF",
        text: "#1D1B20",
        secondary: "#49454F",
        accent: "#6750A4",
        on_accent: "#FFFFFF",
        link: "#6750A4",
        signature: ["#6750A4", "#D29AE8"],
        radius: 20,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Tonal,
        control_radius: 20,
        border: "#DDDDDE",
        card_opacity: 100,
        shadow: Shadow::Soft,
        motion: 300,
    },
    Theme {
        id: "oled-black",
        name: "OLED Black",
        dark: true,
        background: ["#000000", "#000000", "#000000"],
        surface: "#101010",
        text: "#FFFFFF",
        secondary: "#A8A8A8",
        accent: "#4DA3FF",
        on_accent: "#000000",
        link: "#4DA3FF",
        signature: ["#4DA3FF", "#FFFFFF"],
        radius: 10,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Flat,
        control_radius: 10,
        border: "#343434",
        card_opacity: 100,
        shadow: Shadow::None,
        motion: 200,
    },
    Theme {
        id: "rgb-gamer",
        name: "RGB Gamer",
        dark: true,
        background: ["#09090F", "#1C0A26", "#06202A"],
        surface: "#17171F",
        text: "#F5F5FA",
        secondary: "#B4B4C4",
        accent: "#FF3B5C",
        on_accent: "#000000",
        link: "#FF3B5C",
        signature: ["#FF2D55", "#00E5FF"],
        radius: 6,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Neon,
        control_radius: 4,
        border: "#972B41",
        card_opacity: 90,
        shadow: Shadow::Glow,
        motion: 150,
    },
    Theme {
        id: "cyberpunk",
        name: "Cyberpunk",
        dark: true,
        background: ["#0D0221", "#261447", "#1B0636"],
        surface: "#24123F",
        text: "#F7F3FF",
        secondary: "#C3B4DC",
        accent: "#FCEE0A",
        on_accent: "#000000",
        link: "#FCEE0A",
        signature: ["#FF2A6D", "#05D9E8"],
        radius: 2,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Neon,
        control_radius: 0,
        border: "#05D9E8",
        card_opacity: 85,
        shadow: Shadow::Glow,
        motion: 120,
    },
    Theme {
        id: "neon-purple",
        name: "Neon Purple",
        dark: true,
        background: ["#0C0518", "#23083D", "#12061F"],
        surface: "#221037",
        text: "#F8F0FF",
        secondary: "#C4AEDB",
        accent: "#C77DFF",
        on_accent: "#000000",
        link: "#C77DFF",
        signature: ["#9D4EDD", "#FF6BD6"],
        radius: 12,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Neon,
        control_radius: 10,
        border: "#7D4CA5",
        card_opacity: 85,
        shadow: Shadow::Glow,
        motion: 200,
    },
    Theme {
        id: "matrix",
        name: "Matrix",
        dark: true,
        background: ["#000A02", "#03180A", "#000502"],
        surface: "#06200F",
        text: "#C8FFD4",
        secondary: "#6FCF87",
        accent: "#00FF66",
        on_accent: "#000000",
        link: "#00FF66",
        signature: ["#008F39", "#00FF66"],
        radius: 2,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Neon,
        control_radius: 0,
        border: "#008F39",
        card_opacity: 90,
        shadow: Shadow::Glow,
        motion: 80,
    },
    Theme {
        id: "galaxy",
        name: "Galaxy",
        dark: true,
        background: ["#090B24", "#2A1650", "#0D2447"],
        surface: "#1D1C46",
        text: "#F3F1FF",
        secondary: "#B7B5DC",
        accent: "#A29BFF",
        on_accent: "#000000",
        link: "#A29BFF",
        signature: ["#6C63FF", "#FF8AD8"],
        radius: 16,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Glass,
        control_radius: 12,
        border: "#504F72",
        card_opacity: 65,
        shadow: Shadow::Deep,
        motion: 300,
    },
    Theme {
        id: "ocean",
        name: "Ocean",
        dark: true,
        background: ["#031B2E", "#06405A", "#042638"],
        surface: "#0B3A52",
        text: "#EAF8FF",
        secondary: "#A9CCDC",
        accent: "#3FD0E0",
        on_accent: "#000000",
        link: "#3FD0E0",
        signature: ["#1277B0", "#5FF0E0"],
        radius: 14,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Glass,
        control_radius: 12,
        border: "#41687C",
        card_opacity: 65,
        shadow: Shadow::Deep,
        motion: 300,
    },
    Theme {
        id: "sunset",
        name: "Sunset",
        dark: false,
        background: ["#FFE9D6", "#FFD0C2", "#F7D6E6"],
        surface: "#FFF7F1",
        text: "#3A1524",
        secondary: "#6E4050",
        accent: "#C2371E",
        on_accent: "#FFFFFF",
        link: "#AE321F",
        signature: ["#F2603C", "#FFB347"],
        radius: 16,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Tonal,
        control_radius: 16,
        border: "#E1D5D2",
        card_opacity: 80,
        shadow: Shadow::Soft,
        motion: 250,
    },
    Theme {
        id: "dracula",
        name: "Dracula",
        dark: true,
        background: ["#282A36", "#2D2F3F", "#21222C"],
        surface: "#383A4C",
        text: "#F8F8F2",
        secondary: "#BFC4DC",
        accent: "#BD93F9",
        on_accent: "#000000",
        link: "#BD93F9",
        signature: ["#FF79C6", "#8BE9FD"],
        radius: 8,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Flat,
        control_radius: 6,
        border: "#555665",
        card_opacity: 100,
        shadow: Shadow::Soft,
        motion: 180,
    },
    Theme {
        id: "nord",
        name: "Nord",
        dark: true,
        background: ["#2E3440", "#343D4C", "#2B303B"],
        surface: "#3B4252",
        text: "#ECEFF4",
        secondary: "#C2CAD8",
        accent: "#88C0D0",
        on_accent: "#000000",
        link: "#88C0D0",
        signature: ["#5E81AC", "#88C0D0"],
        radius: 8,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Flat,
        control_radius: 6,
        border: "#565C6A",
        card_opacity: 100,
        shadow: Shadow::Soft,
        motion: 180,
    },
    Theme {
        id: "kabyle",
        name: "Kabyle",
        dark: false,
        background: ["#DCEEFA", "#E6F5DD", "#FFF1C2"],
        surface: "#FFFFFF",
        text: "#1A2633",
        secondary: "#4C5A66",
        accent: "#C8102E",
        on_accent: "#FFFFFF",
        link: "#C8102E",
        signature: ["#0A6EBD", "#3FA535"],
        radius: 8,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Flat,
        control_radius: 8,
        border: "#DDDEE0",
        card_opacity: 92,
        shadow: Shadow::Soft,
        motion: 200,
    },
    Theme {
        id: "rarar-signature",
        name: "RARAR Signature",
        dark: true,
        background: ["#090620", "#120A41", "#0E2A4A"],
        surface: "#1B1650",
        text: "#F2F5FF",
        secondary: "#B3B9DE",
        accent: "#59C7E8",
        on_accent: "#000000",
        link: "#59C7E8",
        signature: ["#6C7DFF", "#59C7E8"],
        radius: 16,
        material: Material::Solid,
        opacity: 100,
        controls: Controls::Glass,
        control_radius: 14,
        border: "#4F4C7A",
        card_opacity: 62,
        shadow: Shadow::Deep,
        motion: 280,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: &str) -> f64 {
        assert!(color.len() == 7 && color.starts_with('#'), "{color}");
        let part = |i: usize| {
            let c = f64::from(u8::from_str_radix(&color[i..i + 2], 16).unwrap()) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5)
    }

    /// Le contraste défini par les règles d'accessibilité du Web (WCAG).
    fn contrast(a: &str, b: &str) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_theme_is_readable() {
        for t in &THEMES {
            for back in t.background.iter().chain([&t.surface]) {
                for (what, color, least) in [
                    ("texte", t.text, 7.0),
                    ("secondaire", t.secondary, 4.5),
                    ("lien", t.link, 4.5),
                    ("accent", t.accent, 3.0),
                ] {
                    let found = contrast(color, back);
                    assert!(found >= least, "{} : {what} sur {back}, {found:.2}", t.name);
                }
                assert_eq!(t.dark, luminance(back) < luminance(t.text), "{}", t.name);
            }
            assert!(
                contrast(t.on_accent, t.accent) >= 4.5,
                "{} : bouton",
                t.name
            );
            assert!(
                luminance(t.border) >= 0.0
                    && t.control_radius <= 24
                    && (50..=100).contains(&t.card_opacity)
                    && t.motion <= 400,
                "{}",
                t.name
            );
            assert!(
                t.signature.iter().all(|c| luminance(c) >= 0.0)
                    && t.radius <= 24
                    && t.opacity <= 100,
                "{}",
                t.name
            );
        }
    }

    #[test]
    fn every_theme_is_unique() {
        for (i, t) in THEMES.iter().enumerate() {
            assert!(
                t.id.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "{}",
                t.id
            );
            assert!(
                THEMES[..i]
                    .iter()
                    .all(|u| u.id != t.id && u.name != t.name && u.background != t.background),
                "{}",
                t.name
            );
            assert_eq!(theme(t.id), Some(t));
        }
        assert_eq!(theme("inconnu"), None);
    }
}
