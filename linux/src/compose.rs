//! Une archive en préparation : son contenu et ses réglages.

use std::path::{Path, PathBuf};

use gtk::glib;
use rarar_core::{ArchiveFormat, CompressionLevel, CreateOptions};

#[derive(Debug, Clone)]
pub struct Compose {
    pub inputs: Vec<PathBuf>,
    pub name: String,
    pub folder: PathBuf,
    pub format: ArchiveFormat,
    pub level: CompressionLevel,
    pub encrypts: bool,
    pub password: String,
    pub confirmation: String,
}

impl Compose {
    pub fn new(paths: &[PathBuf], format: ArchiveFormat, level: CompressionLevel) -> Self {
        let folder = paths.first().and_then(|p| p.parent()).map_or_else(glib::home_dir, Path::to_path_buf);
        let mut compose = Self {
            inputs: Vec::new(),
            name: default_name(paths),
            folder,
            format,
            level,
            encrypts: false,
            password: String::new(),
            confirmation: String::new(),
        };
        compose.add(paths);
        compose
    }

    pub fn add(&mut self, paths: &[PathBuf]) {
        for path in paths {
            if !self.inputs.contains(path) {
                self.inputs.push(path.clone());
            }
        }
    }

    pub fn format_hint(&self) -> &'static str {
        match self.format {
            ArchiveFormat::Zip => "S’ouvre partout, sans rien installer",
            _ => "Plus compact, mais plus lent à créer",
        }
    }

    pub fn encryption_hint(&self) -> &'static str {
        match self.format {
            ArchiveFormat::Zip => "Chiffrement AES-256. Dans un ZIP, les noms des fichiers restent visibles.",
            _ => "Chiffrement AES-256, noms des fichiers compris.",
        }
    }

    fn extension(&self) -> &'static str {
        if self.format == ArchiveFormat::SevenZ { ".7z" } else { ".zip" }
    }

    fn clean_name(&self) -> &str {
        let name = self.name.trim();
        // Ne pas doubler une extension déjà tapée.
        let cut = name.len().saturating_sub(self.extension().len());
        match name.get(cut..) {
            Some(end) if end.eq_ignore_ascii_case(self.extension()) => &name[..cut],
            _ => name,
        }
    }

    /// Ce qui empêche de lancer la compression, `None` si tout est prêt.
    pub fn problem(&self) -> Option<&'static str> {
        let name = self.clean_name();
        if self.inputs.is_empty() {
            Some("Ajouter au moins un fichier.")
        } else if name.is_empty() {
            Some("Donner un nom à l’archive.")
        } else if name.contains(['/', '\0']) {
            Some("Ce nom contient un caractère interdit : /")
        } else if name.len() > 240 {
            Some("Ce nom est trop long.")
        } else if self.encrypts && self.password.is_empty() {
            Some("Choisir un mot de passe.")
        } else if self.encrypts && self.password != self.confirmation {
            Some("Les deux mots de passe sont différents.")
        } else {
            None
        }
    }

    /// Le moteur numérote lui-même l'archive si le nom est déjà pris.
    pub fn options(&self, exclude_junk: bool) -> CreateOptions {
        CreateOptions {
            inputs: self.inputs.clone(),
            output_path: self.folder.join(format!("{}{}", self.clean_name(), self.extension())),
            format: self.format,
            level: self.level,
            password: self.encrypts.then(|| self.password.clone()),
            threads: 0,
            exclude_junk,
        }
    }
}

/// Un seul élément donne son nom à l'archive. Même règle que dans le menu du gestionnaire de fichiers.
fn default_name(paths: &[PathBuf]) -> String {
    let [path] = paths else { return "Archive".into() };
    let name = if path.is_dir() { path.file_name() } else { path.file_stem() };
    name.map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()).unwrap_or("Archive".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_names_and_problems() {
        let t = tempfile::TempDir::new().unwrap();
        let file = t.path().join("Mon rapport.txt");
        std::fs::write(&file, "x").unwrap();
        let mut c = Compose::new(std::slice::from_ref(&file), ArchiveFormat::Zip, CompressionLevel::Normal);
        assert_eq!(c.name, "Mon rapport");
        c.name = "déjà.ZIP".into();
        assert_eq!(c.options(true).output_path, t.path().join("déjà.zip"));
        c.name = "é".into();
        assert_eq!(c.options(true).output_path, t.path().join("é.zip"));
        for bad in ["", "  ", ".zip", "a/b"] {
            c.name = bad.into();
            assert!(c.problem().is_some(), "{bad:?}");
        }
        c.name = "ok".into();
        c.encrypts = true;
        c.password = "a".into();
        assert!(c.problem().is_some());
        c.confirmation = "a".into();
        assert_eq!(c.problem(), None);
        c.add(&[file]);
        assert_eq!(c.inputs.len(), 1);
        c.inputs.clear();
        assert!(c.problem().is_some());
    }

    #[test]
    fn folders_keep_their_whole_name() {
        let t = tempfile::TempDir::new().unwrap();
        let folder = t.path().join("Vacances 2026.été");
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(default_name(&[folder]), "Vacances 2026.été");
        assert_eq!(default_name(&["a".into(), "b".into()]), "Archive");
    }
}
