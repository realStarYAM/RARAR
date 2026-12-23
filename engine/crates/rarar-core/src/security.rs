//! Protection contre les chemins piégés (« Zip-Slip »). Dérivé de RustyRAR (© Sujalx7, MIT).

use crate::error::{Error, Result};

/// Normalise un chemin d'archive en segments relatifs séparés par `/`.
/// Refuse `..`, les chemins absolus, les lettres de lecteur et les octets nuls.
/// Renvoie une chaîne vide pour la racine (`.` ou `./`).
pub fn normalize(raw: &str) -> Result<String> {
    let unsafe_path =
        |reason: &str| Error::UnsafePath { entry: raw.to_owned(), reason: reason.to_owned() };
    if raw.contains('\0') {
        return Err(unsafe_path("contains a NUL byte"));
    }
    let slashed = raw.replace('\\', "/");
    let bytes = slashed.as_bytes();
    if slashed.starts_with('/')
        || (bytes.get(1) == Some(&b':') && bytes[0].is_ascii_alphabetic())
    {
        return Err(unsafe_path("absolute path"));
    }
    let mut out = String::with_capacity(slashed.len());
    for segment in slashed.split('/') {
        match segment {
            "" | "." => continue,
            ".." => return Err(unsafe_path("parent directory traversal")),
            s => {
                if !out.is_empty() {
                    out.push('/');
                }
                out.push_str(s);
            }
        }
    }
    Ok(out)
}

/// Vrai si un lien situé à `link` (chemin dans l'archive) et pointant vers `target` reste
/// dans le dossier d'extraction.
pub fn link_stays_inside(link: &str, target: &str) -> bool {
    if target.is_empty() || target.starts_with('/') || target.contains('\0') {
        return false;
    }
    // Windows comprend aussi `\\`, `C:` et `.. ` avec une espace finale. Un `:` placé ailleurs est
    // sans danger : `platform::symlink` l'adapte, comme dans le nom des fichiers.
    let drive = matches!(target.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic());
    if cfg!(windows) && (drive || target.contains('\\')) {
        return false;
    }
    let mut depth = link.split('/').count() as i64 - 1;
    for segment in target.split('/') {
        match segment {
            s if cfg!(windows) && s.len() > 2 && s.trim_end_matches(['.', ' ']).is_empty() => depth -= 1,
            "" | "." => {}
            ".." => depth -= 1,
            _ => depth += 1,
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_zip_slip_variants() {
        for bad in [
            "../evil.txt",
            "a/../../evil.txt",
            "a/..",
            "..\\..\\Windows\\System32\\cmd.exe",
            "/etc/passwd",
            "\\\\server\\share",
            "C:\\Users\\victim\\bad.txt",
            "D:relative_drive.txt",
            "//server/share/file.txt",
            "foo\0bar.txt",
        ] {
            assert!(normalize(bad).is_err(), "{bad:?} aurait dû être refusé");
        }
    }

    #[test]
    fn accepts_and_cleans_safe_paths() {
        assert_eq!(normalize("./crates//core/src/lib.rs").unwrap(), "crates/core/src/lib.rs");
        assert_eq!(normalize("docs\\readme.md").unwrap(), "docs/readme.md");
        assert_eq!(normalize("dossier/").unwrap(), "dossier");
        assert_eq!(normalize("./").unwrap(), "");
        assert_eq!(normalize("a..b/...").unwrap(), "a..b/...");
        // Interdit sur un disque Windows, où `platform::disk_path` l'adaptera.
        assert_eq!(normalize("drivers/aux.c").unwrap(), "drivers/aux.c");
    }

    #[test]
    fn links_must_stay_inside() {
        assert!(link_stays_inside("App.app/Frameworks/X", "Versions/A/X"));
        assert!(link_stays_inside("a/b/link", "../c"));
        assert!(!link_stays_inside("link", ".."));
        assert!(!link_stays_inside("a/link", "../../etc"));
        assert!(!link_stays_inside("a/link", "x/../../../etc/x"));
        assert!(!link_stays_inside("link", "/etc/passwd"));
        if cfg!(windows) {
            for bad in ["..\\x", "C:x", "C:/x", ".. /x", ".../x", "a/.. /.. /x"] {
                assert!(!link_stays_inside("link", bad), "{bad:?}");
            }
            assert!(link_stays_inside("link", "note 12:30.txt"));
        }
    }
}
