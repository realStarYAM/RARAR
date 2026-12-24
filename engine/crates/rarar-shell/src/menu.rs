//! Ce que le menu propose, selon les fichiers choisis.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Open,
    Extract,
    ExtractTo,
    Test,
    Zip,
    SevenZ,
    Compress,
}

impl Action {
    pub const ALL: [Self; 7] =
        [Self::Open, Self::Extract, Self::ExtractTo, Self::Test, Self::Zip, Self::SevenZ, Self::Compress];

    /// Option comprise par `RARAR.exe` : voir `windows/RARAR/Support/CommandLine.cs`.
    pub fn option(self) -> &'static str {
        match self {
            Self::Open => "--ouvrir",
            Self::Extract => "--extraire",
            Self::ExtractTo => "--extraire-vers",
            Self::Test => "--verifier",
            Self::Zip => "--zip",
            Self::SevenZ => "--7z",
            Self::Compress => "--compresser",
        }
    }

    pub fn title(self, files: &[PathBuf]) -> String {
        match self {
            Self::Open => "Ouvrir avec RARAR".into(),
            Self::Extract => "Extraire ici".into(),
            Self::ExtractTo => "Extraire vers…".into(),
            Self::Test => "Vérifier".into(),
            Self::Zip => format!("Compresser en « {}.zip »", archive_name(files)),
            Self::SevenZ => format!("Compresser en « {}.7z »", archive_name(files)),
            Self::Compress => "Compresser avec des options…".into(),
        }
    }

    pub fn is_visible(self, files: &[PathBuf]) -> bool {
        let archives = !files.is_empty() && files.iter().all(|f| is_archive(f));
        match self {
            Self::Open => archives && files.len() == 1,
            Self::Extract | Self::ExtractTo | Self::Test => archives,
            Self::Zip | Self::SevenZ | Self::Compress => !files.is_empty(),
        }
    }
}

/// Même liste que `detect.rs`, sans accéder au disque : le menu doit s'ouvrir aussitôt.
pub fn is_archive(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    let old_volume = ext.len() == 3 && ext.starts_with('r') && ext[1..].bytes().all(|b| b.is_ascii_digit());
    old_volume || ["rar", "zip", "7z", "tar", "gz", "tgz", "zst", "zstd", "tzst"].contains(&ext.as_str())
}

/// Un seul élément donne son nom à l'archive. Même règle que `ComposeModel` dans l'app.
fn archive_name(files: &[PathBuf]) -> String {
    let [file] = files else { return "Archive".into() };
    let name = if file.is_dir() { file.file_name() } else { file.file_stem() };
    let name = name.map_or("Archive".into(), |n| n.to_string_lossy().into_owned());
    match name.chars().count() {
        0..=40 => name,
        _ => format!("{}…", name.chars().take(39).collect::<String>()),
    }
}

/// Lance l'app. Les chemins passent par un fichier : une grande sélection dépasserait la longueur
/// permise à une ligne de commande. L'app efface ce fichier après l'avoir lu.
pub fn launch(app: &Path, action: Action, files: &[PathBuf]) -> io::Result<()> {
    let list = write_list(&std::env::temp_dir(), files)?;
    let started = Command::new(app).arg(action.option()).arg("--liste").arg(&list).spawn();
    started.map(drop).inspect_err(|_| drop(fs::remove_file(&list)))
}

pub fn write_list(folder: &Path, files: &[PathBuf]) -> io::Result<PathBuf> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    loop {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!("rarar-{}-{n}.liste", std::process::id()));
        let mut out = match fs::File::create_new(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            other => other?,
        };
        let lines: Vec<String> = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
        out.write_all(lines.join("\n").as_bytes())?;
        return Ok(path);
    }
}

pub fn app_beside(library: OsString) -> PathBuf {
    PathBuf::from(library).with_file_name("RARAR.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible(files: &[&str]) -> Vec<Action> {
        let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        Action::ALL.into_iter().filter(|a| a.is_visible(&files)).collect()
    }

    #[test]
    fn choices_follow_the_selection() {
        use Action::*;
        assert_eq!(visible(&["a.RAR"]), Action::ALL);
        assert_eq!(visible(&["a.zip", "b.r07"]), [Extract, ExtractTo, Test, Zip, SevenZ, Compress]);
        assert_eq!(visible(&["a.zip", "b.txt"]), [Zip, SevenZ, Compress]);
        assert_eq!(visible(&["dossier"]), [Zip, SevenZ, Compress]);
        assert!(visible(&[]).is_empty());
    }

    #[test]
    fn titles_name_the_archive() {
        let t = tempfile::TempDir::new().unwrap();
        let folder = t.path().join("Vacances 2026.été");
        fs::create_dir(&folder).unwrap();
        assert_eq!(Action::Zip.title(&[folder]), "Compresser en « Vacances 2026.été.zip »");
        assert_eq!(Action::SevenZ.title(&["C:/x/rapport.pdf".into()]), "Compresser en « rapport.7z »");
        assert_eq!(Action::Zip.title(&["a".into(), "b".into()]), "Compresser en « Archive.zip »");
    }

    #[test]
    fn list_keeps_every_path() {
        let t = tempfile::TempDir::new().unwrap();
        let files = [PathBuf::from(r"C:\été ❤️\a b.txt"), PathBuf::from(r"\\serveur\x")];
        let list = write_list(t.path(), &files).unwrap();
        assert_eq!(fs::read_to_string(list).unwrap(), "C:\\été ❤️\\a b.txt\n\\\\serveur\\x");
    }
}
