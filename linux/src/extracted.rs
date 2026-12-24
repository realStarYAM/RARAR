//! Éléments isolés, extraits dans `~/.cache/rarar` pour les ouvrir ou les faire glisser.

use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use gtk::glib;
use rarar_core::{ConflictPolicy, ExtractOptions, ExtractTarget};

use crate::engine::{Failure, Request, run_blocking};
use crate::tree::Item;

fn root() -> PathBuf {
    glib::user_cache_dir().join("rarar")
}

fn mine() -> PathBuf {
    root().join(std::process::id().to_string())
}

/// Efface ce qu'ont laissé les lancements précédents.
pub fn remove_old() {
    for folder in fs::read_dir(root()).into_iter().flatten().flatten() {
        let name = folder.file_name();
        let Some(pid) = name.to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let running = fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|c| c.starts_with("rarar"));
        if pid != std::process::id() && !running {
            let _ = fs::remove_dir_all(folder.path());
        }
    }
}

pub fn remove_mine() {
    let _ = fs::remove_dir_all(mine());
}

/// Rend l'emplacement de l'élément extrait. Bloque : à appeler hors du fil de l'interface.
pub fn extract(item: &Item, archive: &Path, password: Option<String>) -> Result<PathBuf, Failure> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let target = mine().join(COUNTER.fetch_add(1, Ordering::Relaxed).to_string());
    // Lisible par l'utilisateur seulement : l'archive pouvait être protégée.
    DirBuilder::new().recursive(true).mode(0o700).create(&target).map_err(|e| Failure::from(rarar_core::Error::Io(e)))?;
    let run = || {
        run_blocking(Request::Extract(ExtractOptions {
            archive_path: archive.to_path_buf(),
            target: ExtractTarget::Custom(target.clone()),
            password,
            selected_entries: vec![item.id.clone()],
            single_file: !item.is_folder,
            conflict: ConflictPolicy::default(),
            threads: 0,
        }))?;
        // Un seul élément a été demandé : chaque dossier traversé n'en contient donc qu'un. Un lien ne
        // donne rien à ouvrir, sa cible n'est pas extraite avec lui.
        let mut path = target.clone();
        for _ in item.id.split('/') {
            let mut inside = fs::read_dir(&path).map_err(|_| Failure::not_extracted())?.flatten();
            path = match (inside.next(), inside.next()) {
                (Some(only), None) if only.file_type().is_ok_and(|t| !t.is_symlink()) => only.path(),
                _ => return Err(Failure::not_extracted()),
            };
        }
        Ok(path)
    };
    run().inspect_err(|_| drop(fs::remove_dir_all(&target)))
}

/// Fichiers qui peuvent agir sur l'ordinateur : RARAR ne les lance pas depuis une archive.
pub fn is_program(name: &str) -> bool {
    const PROGRAMS: [&str; 34] = [
        "desktop", "sh", "bash", "zsh", "fish", "csh", "ksh", "run", "bin", "elf", "so", "appimage", "deb", "rpm", "snap",
        "flatpak", "flatpakref", "flatpakrepo", "py", "pyc", "pyz", "pl", "rb", "js", "jar", "jnlp", "exe", "msi", "bat",
        "cmd", "com", "scr", "ps1", "iso",
    ];
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    PROGRAMS.contains(&ext.as_str())
}

/// Même question, d'après le contenu : un programme sans extension reste un programme.
pub fn looks_like_program(file: &Path) -> bool {
    use std::io::Read;
    let mut head = [0; 4];
    let read = fs::File::open(file).and_then(|mut f| f.read_exact(&mut head));
    head.starts_with(b"#!") || (read.is_ok() && (&head == b"\x7fELF" || head.starts_with(b"MZ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Tree;
    use rarar_core::{ArchiveFormat, CompressionLevel, CreateOptions, list_archive};

    fn create(folder: &Path, name: &str, input: &str, format: ArchiveFormat) -> (PathBuf, Tree) {
        let options = CreateOptions {
            inputs: vec![folder.join(input)],
            output_path: folder.join(name),
            format,
            level: CompressionLevel::Fast,
            password: None,
            threads: 0,
            exclude_junk: true,
        };
        let archive = run_blocking(Request::Create(options)).unwrap().output_path;
        let tree = Tree::new(&list_archive(&archive, None).unwrap().entries);
        (archive, tree)
    }

    fn find(tree: &Tree, name: &str) -> Item {
        tree.all.iter().find(|i| i.name() == name).unwrap().clone()
    }

    #[test]
    fn dragged_items_are_extracted() {
        let t = tempfile::TempDir::new().unwrap();
        fs::create_dir_all(t.path().join("Projet/été")).unwrap();
        fs::write(t.path().join("Projet/été/note.txt"), "bonjour").unwrap();
        let (archive, tree) = create(t.path(), "p.zip", "Projet", ArchiveFormat::Zip);
        let file = extract(&find(&tree, "note.txt"), &archive, None).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "bonjour");
        let folder = extract(&find(&tree, "été"), &archive, None).unwrap();
        assert!(folder.ends_with("été") && folder.join("note.txt").is_file());
    }

    #[test]
    fn opening_a_link_explains_instead_of_following_it() {
        let t = tempfile::TempDir::new().unwrap();
        let project = t.path().join("Projet");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("cible.txt"), "bonjour").unwrap();
        std::os::unix::fs::symlink("cible.txt", project.join("lien.txt")).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", project.join("fuite.txt")).unwrap();
        let (archive, tree) = create(t.path(), "p.tar", "Projet", ArchiveFormat::Tar);
        for name in ["lien.txt", "fuite.txt"] {
            let link = find(&tree, name);
            assert!(link.is_link, "{name}");
            assert_eq!(extract(&link, &archive, None), Err(Failure::not_extracted()), "{name}");
        }
    }

    #[test]
    fn programs_are_recognised() {
        for yes in ["a.desktop", "x.AppImage", "install.SH", "setup.exe"] {
            assert!(is_program(yes), "{yes}");
        }
        for no in ["a.txt", "photo.png", "sh", "LISEZMOI"] {
            assert!(!is_program(no), "{no}");
        }
        let t = tempfile::TempDir::new().unwrap();
        let file = t.path().join("outil");
        for (content, expected) in [("#!/bin/sh\n", true), ("\x7fELF.", true), ("bonjour", false), ("", false)] {
            fs::write(&file, content).unwrap();
            assert_eq!(looks_like_program(&file), expected, "{content:?}");
        }
    }
}
