//! Réglages, enregistrés dans `~/.config/rarar/reglages.json`.

use std::path::{Path, PathBuf};
use std::{fs, io};

use gtk::glib;
use rarar_core::{ArchiveFormat, CompressionLevel};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: Theme,
    /// Un des 25 thèmes du moteur. Aucun : l'apparence du système, selon `theme`.
    pub style: Option<String>,
    /// Transparences, ombres, lueurs et animations des thèmes.
    pub effects: bool,
    pub reveal_when_done: bool,
    pub exclude_junk: bool,
    pub extract_on_open: bool,
    pub show_preview: bool,
    pub format: ArchiveFormat,
    pub level: CompressionLevel,
    pub recents: Vec<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            style: None,
            effects: true,
            reveal_when_done: true,
            exclude_junk: true,
            extract_on_open: false,
            show_preview: true,
            format: ArchiveFormat::Zip,
            level: CompressionLevel::Normal,
            recents: Vec::new(),
        }
    }
}

fn default_file() -> PathBuf {
    glib::user_config_dir().join("rarar/reglages.json")
}

impl Prefs {
    pub fn load() -> Self {
        Self::load_from(&default_file())
    }

    fn load_from(file: &Path) -> Self {
        fs::read(file).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Err(e) = self.save_to(&default_file()) {
            eprintln!("RARAR : réglages non enregistrés : {e}");
        }
    }

    fn save_to(&self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        // Écrit à part puis remplace : une coupure ne laisse jamais un fichier à moitié écrit.
        let temp = file.with_extension("tmp");
        fs::write(&temp, serde_json::to_string_pretty(self)?)?;
        fs::rename(temp, file)
    }

    pub fn add_recent(&mut self, path: &Path) {
        let Some(path) = path.to_str() else { return };
        self.recents.retain(|r| r != path);
        self.recents.insert(0, path.to_owned());
        self.recents.truncate(10);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_survive_damage() {
        let t = tempfile::TempDir::new().unwrap();
        let file = t.path().join("r/reglages.json");
        let prefs = Prefs { theme: Theme::Dark, style: Some("ocean".into()), effects: false, format: ArchiveFormat::SevenZ, ..Prefs::default() };
        prefs.save_to(&file).unwrap();
        assert_eq!(Prefs::load_from(&file), prefs);
        fs::write(&file, r#"{"theme":"light"}"#).unwrap();
        assert_eq!(Prefs::load_from(&file), Prefs { theme: Theme::Light, ..Prefs::default() });
        fs::write(&file, "{abîmé").unwrap();
        assert_eq!(Prefs::load_from(&file), Prefs::default());
    }
}
