//! Habille l'app avec les thèmes du moteur : couleurs, boutons, menus, transparence, ombres et animations.
//!
//! Une seule feuille de style est ajoutée à celle de Libadwaita, et remplacée quand le thème change.

use std::cell::{Cell, OnceCell};
use std::fmt::Write;

use gtk::{cairo, gdk};
use rarar_core::themes::{Controls, Shadow, Theme};

thread_local! {
    static SHEET: OnceCell<gtk::CssProvider> = const { OnceCell::new() };
    static CURRENT: Cell<Option<&'static Theme>> = const { Cell::new(None) };
}

/// Le thème affiché. Aucun : l'apparence normale de Libadwaita.
pub fn current() -> Option<&'static Theme> {
    CURRENT.get()
}

pub fn apply(theme: Option<&'static Theme>, effects: bool, otherwise: adw::ColorScheme) {
    let manager = adw::StyleManager::default();
    // Le contraste élevé demandé au système passe avant nos couleurs.
    let theme = theme.filter(|_| !manager.is_high_contrast());
    manager.set_color_scheme(match theme {
        Some(t) if t.dark => adw::ColorScheme::ForceDark,
        Some(_) => adw::ColorScheme::ForceLight,
        None => otherwise,
    });
    CURRENT.set(theme);
    let Some(display) = gdk::Display::default() else { return };
    SHEET.with(|sheet| {
        let sheet = sheet.get_or_init(|| {
            let sheet = gtk::CssProvider::new();
            gtk::style_context_add_provider_for_display(&display, &sheet, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
            sheet
        });
        // Les variables datent de Libadwaita 1.6. Avant, seules les couleurs nommées existent.
        let variables = (adw::major_version(), adw::minor_version()) >= (1, 6);
        sheet.load_from_string(&theme.map(|t| css(t, effects, variables)).unwrap_or_default());
    });
}

/// La couleur, en trois nombres entre 0 et 1.
pub fn rgb(color: &str) -> (f64, f64, f64) {
    let part = |i: usize| color.get(i..i + 2).and_then(|c| u8::from_str_radix(c, 16).ok()).map_or(0.0, |c| f64::from(c) / 255.0);
    (part(1), part(3), part(5))
}

fn css(t: &Theme, effects: bool, variables: bool) -> String {
    let card = if effects { f64::from(t.card_opacity) / 100.0 } else { 1.0 };
    let names = [
        ("window_bg_color", t.background[1].into()),
        ("window_fg_color", t.text.into()),
        ("view_bg_color", format!("alpha({}, {card:.2})", t.surface)),
        ("view_fg_color", t.text.into()),
        ("headerbar_bg_color", "transparent".into()),
        ("headerbar_backdrop_color", "transparent".into()),
        ("headerbar_fg_color", t.text.into()),
        ("headerbar_shade_color", format!("alpha({}, 0.5)", t.border)),
        ("card_bg_color", format!("alpha({}, {card:.2})", t.surface)),
        ("card_fg_color", t.text.into()),
        ("card_shade_color", format!("alpha({}, 0.12)", t.text)),
        ("sidebar_bg_color", "transparent".into()),
        ("sidebar_backdrop_color", "transparent".into()),
        ("sidebar_fg_color", t.text.into()),
        ("dialog_bg_color", t.background[1].into()),
        ("dialog_fg_color", t.text.into()),
        ("popover_bg_color", t.surface.into()),
        ("popover_fg_color", t.text.into()),
        ("accent_bg_color", t.accent.into()),
        ("accent_fg_color", t.on_accent.into()),
        ("accent_color", t.link.into()),
    ];
    let mut css = String::with_capacity(8 << 10);
    for (name, value) in &names {
        let _ = writeln!(css, "@define-color {name} {value};");
    }
    if variables {
        css.push_str(":root {");
        for (name, _) in &names {
            let _ = write!(css, " --{}: @{name};", name.replace('_', "-"));
        }
        css.push_str(" }\n");
    }
    // Un dégradé de l'accent s'éloigne de la couleur du texte posé dessus : il ne peut que mieux se lire.
    let away = if t.on_accent == "#FFFFFF" { "black" } else { "white" };
    for (name, value) in [
        ("t_back0", t.background[0]),
        ("t_back1", t.background[1]),
        ("t_back2", t.background[2]),
        ("t_surface", t.surface),
        ("t_text", t.text),
        ("t_second", t.secondary),
        ("t_accent", t.accent),
        ("t_on", t.on_accent),
        ("t_link", t.link),
        ("t_border", t.border),
        ("t_start", t.signature[0]),
        ("t_end", t.signature[1]),
        ("t_accent2", &format!("mix({}, {away}, 0.22)", t.accent)),
    ] {
        let _ = writeln!(css, "@define-color {name} {value};");
    }
    css.push_str(COMMON);
    if effects && t.background[0] != t.background[1] {
        css.push_str(GLOW);
    }
    css.push_str(match t.controls {
        Controls::Flat => FLAT,
        Controls::Fluent => FLUENT,
        Controls::Glass => GLASS,
        Controls::Bevel => BEVEL,
        Controls::Gloss => GLOSS,
        Controls::Tonal => TONAL,
        Controls::Neon => NEON,
    });
    if effects {
        css.push_str(match t.shadow {
            Shadow::None => "",
            Shadow::Soft => SOFT,
            Shadow::Deep => DEEP,
            Shadow::Glow => NEON_GLOW,
        });
    }
    let motion = if effects { t.motion } else { 0 };
    css.replace("RAYON_BOUTON", &format!("{}px", t.control_radius))
        .replace("RAYON", &format!("{}px", t.radius))
        .replace("DUREE", &format!("{motion}ms"))
}

const COMMON: &str = "
window.background { color: @t_text; background-color: @t_back1; background-image: linear-gradient(135deg, @t_back0, @t_back1 50%, @t_back2); }
.accueil, .fleche { transition-duration: DUREE; }
.dim-label, .dimmed, row .subtitle, .title .subtitle { opacity: 1; color: @t_second; }
columnview header button, columnview header button * { opacity: 1; color: @t_second; }
headerbar .subtitle { opacity: 1; color: @t_second; }
toolbarview > .top-bar, toolbarview > .bottom-bar, headerbar { background: none; box-shadow: none; }
.card, list.boxed-list { background-color: @card_bg_color; border-radius: RAYON; border: 1px solid alpha(@t_border, 0.9); box-shadow: none; }
list.boxed-list > row:first-child { border-top-left-radius: RAYON; border-top-right-radius: RAYON; }
list.boxed-list > row:last-child { border-bottom-left-radius: RAYON; border-bottom-right-radius: RAYON; }
popover > contents { background-color: @t_surface; color: @t_text; border: 1px solid @t_border; border-radius: RAYON_BOUTON; }
popover > contents modelbutton, popover > contents row { border-radius: RAYON_BOUTON; transition: background-color DUREE; }
.corps entry { border-radius: RAYON_BOUTON; border: 1px solid alpha(@t_border, 0.8); transition: border-color DUREE; }
.corps entry:focus-within { border-color: @t_accent; }
.habille, menubutton.habille > button, .response-area button { color: @t_text; border-radius: RAYON_BOUTON; background-color: alpha(@t_text, 0.10); transition: all DUREE; }
.habille:hover, menubutton.habille > button:hover, .response-area button:hover { background-color: alpha(@t_text, 0.17); }
.habille:active, menubutton.habille > button:active, .response-area button:active { background-color: alpha(@t_text, 0.25); }
menubutton.habille { background: none; border: none; box-shadow: none; padding: 0; }
button.suggested-action, splitbutton.suggested-action > button, splitbutton.suggested-action > menubutton > button { color: @t_on; background-color: @t_accent; transition: all DUREE; }
button.suggested-action, .pill.suggested-action { border-radius: RAYON_BOUTON; }
splitbutton.suggested-action, splitbutton.suggested-action > button { border-top-left-radius: RAYON_BOUTON; border-bottom-left-radius: RAYON_BOUTON; }
splitbutton.suggested-action, splitbutton.suggested-action > menubutton > button { border-top-right-radius: RAYON_BOUTON; border-bottom-right-radius: RAYON_BOUTON; }
splitbutton.suggested-action > button { border-top-right-radius: 0; border-bottom-right-radius: 0; }
splitbutton.suggested-action > menubutton > button { border-top-left-radius: 0; border-bottom-left-radius: 0; }
button.suggested-action:hover, splitbutton.suggested-action > button:hover, splitbutton.suggested-action > menubutton > button:hover { background-color: @t_accent2; background-image: none; }
";

/// Deux lueurs fixes derrière les cartes : elles donnent au verre quelque chose à laisser voir.
const GLOW: &str = "
window.background { background-image: radial-gradient(circle at 12% 8%, alpha(@t_start, 0.20), alpha(@t_start, 0) 42%), radial-gradient(circle at 90% 94%, alpha(@t_end, 0.20), alpha(@t_end, 0) 46%), linear-gradient(135deg, @t_back0, @t_back1 50%, @t_back2); }
";
const FLAT: &str = "";
const FLUENT: &str = "
.habille, menubutton.habille > button, .response-area button { background-color: alpha(@t_text, 0.06); box-shadow: inset 0 0 0 1px alpha(@t_text, 0.10), inset 0 -1px alpha(@t_text, 0.18); }
button.suggested-action, splitbutton.suggested-action > button, splitbutton.suggested-action > menubutton > button { box-shadow: inset 0 0 0 1px alpha(white, 0.08), inset 0 -1px alpha(black, 0.35); }
";
const GLASS: &str = "
.habille, menubutton.habille > button, .response-area button { background-image: linear-gradient(to bottom, alpha(white, 0.16), alpha(white, 0.02) 55%); box-shadow: inset 0 0 0 1px alpha(@t_border, 0.55), inset 0 1px alpha(white, 0.45); }
button.suggested-action, splitbutton.suggested-action > button, splitbutton.suggested-action > menubutton > button { background-image: linear-gradient(to bottom, @t_accent, @t_accent2); box-shadow: inset 0 1px alpha(white, 0.55), inset 0 0 0 1px alpha(white, 0.18); }
.card, list.boxed-list { background-image: linear-gradient(160deg, alpha(white, 0.10), alpha(white, 0) 40%); }
";
const BEVEL: &str = "
.habille, menubutton.habille > button, .response-area button, button.suggested-action, splitbutton.suggested-action > button, splitbutton.suggested-action > menubutton > button { background-image: none; box-shadow: inset 1px 1px white, inset -1px -1px black, inset -2px -2px #808080; }
.habille, menubutton.habille > button, .response-area button { background-color: #C0C0C0; }
.habille:active, menubutton.habille > button:active, .response-area button:active, button.suggested-action:active { box-shadow: inset 1px 1px black, inset -1px -1px white, inset 2px 2px #808080; }
.card, list.boxed-list, popover > contents { border: none; box-shadow: inset 1px 1px white, inset -1px -1px black, inset -2px -2px #808080; }
headerbar { background-color: @t_accent; color: @t_on; }
headerbar .subtitle { color: @t_on; }
.corps entry { background-color: white; border: none; box-shadow: inset 1px 1px #808080, inset -1px -1px white, inset 2px 2px black; }
";
const GLOSS: &str = "
.habille, menubutton.habille > button, .response-area button { background-color: @t_surface; background-image: linear-gradient(to bottom, @t_surface, mix(@t_surface, @t_back1, 0.45) 49%, mix(@t_surface, @t_back1, 0.9) 50%, @t_surface); box-shadow: inset 0 0 0 1px @t_border, inset 0 1px 0 1px alpha(white, 0.7); }
.habille:hover, menubutton.habille > button:hover, .response-area button:hover { box-shadow: inset 0 0 0 1px @t_accent, inset 0 1px 0 1px alpha(white, 0.7); }
button.suggested-action, splitbutton.suggested-action > button, splitbutton.suggested-action > menubutton > button { background-image: linear-gradient(to bottom, @t_accent, mix(@t_accent, @t_accent2, 0.35) 49%, @t_accent2 50%, @t_accent); box-shadow: inset 0 0 0 1px @t_accent2, inset 0 1px 0 1px alpha(white, 0.35); }
";
const TONAL: &str = "
.habille, menubutton.habille > button, .response-area button { background-color: mix(@t_surface, @t_accent, 0.16); }
.habille:hover, menubutton.habille > button:hover, .response-area button:hover { background-color: mix(@t_surface, @t_accent, 0.24); }
.card, list.boxed-list { border-color: alpha(@t_border, 0.4); }
";
const NEON: &str = "
.habille, menubutton.habille > button, .response-area button { background-color: alpha(@t_accent, 0.06); color: @t_link; box-shadow: inset 0 0 0 1px alpha(@t_accent, 0.75); }
.habille:hover, menubutton.habille > button:hover, .response-area button:hover { background-color: alpha(@t_accent, 0.14); }
.corps entry { border-color: alpha(@t_accent, 0.5); }
";
const SOFT: &str = "
.card, list.boxed-list { box-shadow: 0 1px 3px alpha(black, 0.16), 0 4px 12px alpha(black, 0.08); }
popover > contents { box-shadow: 0 2px 10px alpha(black, 0.22); }
";
const DEEP: &str = "
.card, list.boxed-list { box-shadow: inset 0 1px alpha(white, 0.35), 0 2px 6px alpha(black, 0.14), 0 14px 34px alpha(black, 0.20); }
popover > contents { box-shadow: inset 0 1px alpha(white, 0.35), 0 8px 26px alpha(black, 0.30); }
";
const NEON_GLOW: &str = "
.card, list.boxed-list { box-shadow: 0 0 14px alpha(@t_accent, 0.28); }
popover > contents { box-shadow: 0 0 12px alpha(@t_accent, 0.35); }
button.suggested-action { box-shadow: 0 0 12px alpha(@t_accent, 0.55); }
.habille:hover, menubutton.habille > button:hover { box-shadow: inset 0 0 0 1px @t_accent, 0 0 10px alpha(@t_accent, 0.5); }
";

/// Une petite fenêtre dessinée avec le thème, pour le choisir d'un coup d'œil.
pub fn draw_preview(c: &cairo::Context, t: &Theme, width: f64, height: f64) -> Result<(), cairo::Error> {
    let shape = |x: f64, y: f64, w: f64, h: f64, r: f64| {
        let r = r.min(w / 2.0).min(h / 2.0);
        let quarter = std::f64::consts::FRAC_PI_2;
        c.new_sub_path();
        for (i, (cx, cy)) in [(x + w - r, y + r), (x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r)].into_iter().enumerate() {
            let from = quarter * (i as f64 - 1.0);
            c.arc(cx, cy, r, from, from + quarter);
        }
        c.close_path();
    };
    let paint = |color: &str, alpha: f64| {
        let (r, g, b) = rgb(color);
        c.set_source_rgba(r, g, b, alpha);
    };
    let radius = f64::from(t.radius) / 2.0;
    shape(0.5, 0.5, width - 1.0, height - 1.0, radius.max(2.0));
    let back = cairo::LinearGradient::new(0.0, 0.0, width, height);
    for (i, color) in t.background.iter().enumerate() {
        let (r, g, b) = rgb(color);
        back.add_color_stop_rgb(i as f64 / 2.0, r, g, b);
    }
    c.set_source(&back)?;
    c.fill_preserve()?;
    paint(t.border, 1.0);
    c.set_line_width(1.0);
    c.stroke()?;
    let (x, w) = (width * 0.12, width * 0.76);
    shape(x, height * 0.16, w, height * 0.68, radius);
    paint(t.surface, f64::from(t.card_opacity) / 100.0);
    c.fill_preserve()?;
    paint(t.border, 0.9);
    c.stroke()?;
    for (color, line, part) in [(t.text, 0.29, 0.62), (t.secondary, 0.42, 0.44)] {
        paint(color, 1.0);
        shape(x + w * 0.10, height * line, w * part, 4.0, 2.0);
        c.fill()?;
    }
    let (bar_y, bar_w) = (height * 0.60, w * 0.36);
    shape(x + w * 0.10, bar_y, bar_w, height * 0.15, f64::from(t.control_radius) / 2.0);
    paint(t.accent, 1.0);
    c.fill()?;
    let line = cairo::LinearGradient::new(x + w * 0.54, 0.0, x + w * 0.90, 0.0);
    for (i, color) in t.signature.iter().enumerate() {
        let (r, g, b) = rgb(color);
        line.add_color_stop_rgb(i as f64, r, g, b);
    }
    c.set_source(&line)?;
    shape(x + w * 0.54, bar_y + height * 0.05, w * 0.36, 4.0, 2.0);
    c.fill()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rarar_core::themes::THEMES;

    #[test]
    fn sheets_are_complete() {
        for t in &THEMES {
            for (effects, variables) in [(true, true), (false, false)] {
                let css = css(t, effects, variables);
                assert!(!css.contains("RAYON") && !css.contains("DUREE"), "{}", t.name);
                assert_eq!(css.matches('{').count(), css.matches('}').count(), "{}", t.name);
                assert_eq!(css.contains("--accent-bg-color"), variables);
                assert!(css.len() < 16 << 10, "{} : {}", t.name, css.len());
            }
            // Sans effets : ni ombre portée, ni lueur, ni animation.
            assert!(!css(t, false, true).contains("radial-gradient") && css(t, false, true).contains("0ms"), "{}", t.name);
        }
    }

    #[test]
    fn colors_are_read() {
        assert_eq!(rgb("#FF0033"), (1.0, 0.0, 0.2));
    }
}
