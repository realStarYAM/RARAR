//! Ce que demande une ligne de commande : double-clic ou menu du gestionnaire de fichiers.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use rarar_core::detect_by_extension;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Ouvrir la fenêtre, ou recevoir des fichiers.
    Receive,
    Open,
    Extract,
    ExtractTo,
    Test,
    Zip,
    SevenZ,
    Compress,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub action: Action,
    pub paths: Vec<PathBuf>,
}

impl Request {
    /// Mêmes options que sous Windows. Les chemins relatifs partent de `folder`, le dossier de l'appelant.
    pub fn parse(arguments: &[OsString], folder: &Path) -> Self {
        let (mut action, mut paths, mut options) = (Action::Receive, Vec::new(), true);
        for argument in arguments {
            let known = match argument.to_str() {
                Some("--") if options => {
                    options = false;
                    continue;
                }
                Some("--ouvrir") => Some(Action::Open),
                Some("--extraire") => Some(Action::Extract),
                Some("--extraire-vers") => Some(Action::ExtractTo),
                Some("--verifier") => Some(Action::Test),
                Some("--zip") => Some(Action::Zip),
                Some("--7z") => Some(Action::SevenZ),
                Some("--compresser") => Some(Action::Compress),
                _ => None,
            };
            match known {
                Some(found) if options => action = found,
                _ if argument.is_empty() => {}
                _ => paths.push(folder.join(argument)),
            }
        }
        Self { action, paths }
    }
}

/// Reconnue à son nom : la réponse doit être immédiate.
pub fn is_archive(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    // Les autres volumes d'un RAR découpé : film.r00, film.r01…
    let old_volume = ext.len() == 3 && ext.starts_with('r') && ext[1..].bytes().all(|b| b.is_ascii_digit());
    (old_volume || detect_by_extension(path).is_ok()) && !path.is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Request {
        Request::parse(&arguments.iter().map(OsString::from).collect::<Vec<_>>(), Path::new("/chez moi"))
    }

    #[test]
    fn command_line() {
        let r = parse(&["--extraire", "/é à/a.zip", "b.rar"]);
        assert_eq!(r.action, Action::Extract);
        assert_eq!(r.paths, [PathBuf::from("/é à/a.zip"), "/chez moi/b.rar".into()]);
        assert_eq!(parse(&[]), Request { action: Action::Receive, paths: vec![] });
        // Après « -- », tout est un fichier, même s'il porte le nom d'une option.
        let r = parse(&["--zip", "--", "--7z"]);
        assert_eq!((r.action, r.paths), (Action::Zip, vec![PathBuf::from("/chez moi/--7z")]));
    }

    #[test]
    fn archives_are_recognised_by_name() {
        for yes in ["a.ZIP", "a.tar.gz", "a.tgz", "film.r00", "a.7z", "a.rar", "a.zst"] {
            assert!(is_archive(Path::new(yes)), "{yes}");
        }
        for no in ["a.txt", "a.rtf", "zip", "a.r0x"] {
            assert!(!is_archive(Path::new(no)), "{no}");
        }
        let t = tempfile::TempDir::with_suffix(".zip").unwrap();
        assert!(!is_archive(t.path()), "un dossier n'est pas une archive");
    }
}
