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
            s if cfg!(windows) && is_windows_reserved(s) => {
                return Err(unsafe_path("reserved Windows device name"));
            }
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
    let mut depth = link.split('/').count() as i64 - 1;
    for segment in target.split('/') {
        match segment {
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

/// `CON`, `NUL`, `COM1`… ne sont interdits que sous Windows : ailleurs, `aux.c` est un nom normal.
fn is_windows_reserved(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or(segment).to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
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
        assert_eq!(normalize("drivers/aux.c").is_ok(), !cfg!(windows));
    }

    #[test]
    fn links_must_stay_inside() {
        assert!(link_stays_inside("App.app/Frameworks/X", "Versions/A/X"));
        assert!(link_stays_inside("a/b/link", "../c"));
        assert!(!link_stays_inside("link", ".."));
        assert!(!link_stays_inside("a/link", "../../etc"));
        assert!(!link_stays_inside("a/link", "x/../../../etc/x"));
        assert!(!link_stays_inside("link", "/etc/passwd"));
    }
}
