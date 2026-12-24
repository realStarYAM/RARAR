//! Menus du gestionnaire de fichiers et entrée dans le menu des applications.
//!
//! Les paquets DEB installent ces mêmes fichiers dans `/usr/share`. Pour l'AppImage et le TAR.GZ, RARAR
//! les écrit dans `~/.local/share`, à la demande de l'utilisateur.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::{env, fs};

use gtk::glib;

/// (emplacement dans `share`, contenu). `@RARAR@` : la commande, écrite selon les règles du fichier.
const FILES: [(&str, &str); 10] = [
    ("applications/io.github.realstaryam.RARAR.desktop", include_str!("../data/io.github.realstaryam.RARAR.desktop")),
    ("nautilus-python/extensions/rarar.py", include_str!("../data/nautilus/rarar.py")),
    ("nemo/actions/rarar-extraire.nemo_action", include_str!("../data/nemo/rarar-extraire.nemo_action")),
    ("nemo/actions/rarar-extraire-vers.nemo_action", include_str!("../data/nemo/rarar-extraire-vers.nemo_action")),
    ("nemo/actions/rarar-zip.nemo_action", include_str!("../data/nemo/rarar-zip.nemo_action")),
    ("nemo/actions/rarar-compresser.nemo_action", include_str!("../data/nemo/rarar-compresser.nemo_action")),
    ("kio/servicemenus/rarar-archives.desktop", include_str!("../data/kde/rarar-archives.desktop")),
    ("kio/servicemenus/rarar-compresser.desktop", include_str!("../data/kde/rarar-compresser.desktop")),
    ("Thunar/sendto/rarar-extraire.desktop", include_str!("../data/thunar/rarar-extraire.desktop")),
    ("Thunar/sendto/rarar-compresser.desktop", include_str!("../data/thunar/rarar-compresser.desktop")),
];

/// Le logo, et sa version d'une seule couleur, que GNOME affiche en petit dans les notifications.
const ICONS: [(&str, &[u8]); 2] = [
    (
        "icons/hicolor/512x512/apps/io.github.realstaryam.RARAR.png",
        include_bytes!("../../macos/RARAR/Assets.xcassets/Logo.imageset/Logo.png"),
    ),
    (
        "icons/hicolor/symbolic/apps/io.github.realstaryam.RARAR-symbolic.svg",
        include_bytes!("../data/io.github.realstaryam.RARAR-symbolic.svg"),
    ),
];

/// Le programme à lancer : l'AppImage elle-même, pas ce qu'elle contient.
fn program() -> io::Result<PathBuf> {
    match env::var_os("APPIMAGE") {
        Some(image) => Ok(image.into()),
        None => env::current_exe(),
    }
}

pub fn is_provided_by_system() -> bool {
    env::var_os("APPIMAGE").is_none() && env::current_exe().is_ok_and(|exe| exe.starts_with("/usr"))
}

pub fn is_installed() -> bool {
    glib::user_data_dir().join(FILES[0].0).is_file()
}

/// `rarar-gtk --integrer DOSSIER PROGRAMME` : les mêmes fichiers, pour fabriquer les paquets.
pub fn install_from(arguments: &[std::ffi::OsString]) -> io::Result<()> {
    match arguments {
        [] => install(),
        [share, program] => install_in(Path::new(share), Path::new(program)),
        _ => Err(io::Error::other("il faut un dossier et un programme, ou rien")),
    }
}

pub fn install() -> io::Result<()> {
    install_in(&glib::user_data_dir(), &program()?)?;
    update_menus();
    Ok(())
}

pub fn remove() -> io::Result<()> {
    remove_from(&glib::user_data_dir())?;
    update_menus();
    Ok(())
}

/// L'AppImage a été déplacée ou remplacée par une autre version : ses menus et ses icônes suivent.
pub fn refresh() {
    let Ok(program) = program() else { return };
    if is_provided_by_system() || !is_installed() {
        return;
    }
    if !is_current(&glib::user_data_dir(), &program)
        && let Err(e) = install()
    {
        eprintln!("RARAR : menus non mis à jour : {e}");
    }
}

fn is_current(share: &Path, program: &Path) -> bool {
    let same = |path: &str, bytes: &[u8]| fs::read(share.join(path)).is_ok_and(|found| found == bytes);
    FILES.iter().all(|file| same(file.0, content(*file, program).as_bytes()))
        && ICONS.iter().all(|(path, bytes)| same(path, bytes))
}

fn content((path, text): (&str, &str), program: &Path) -> String {
    let program = program.to_string_lossy();
    let quoted = if path.ends_with(".py") { python_string(&program) } else { desktop_word(&program) };
    text.replace("@RARAR@", &quoted)
}

/// Un mot de la clé `Exec` : entre guillemets, puis protégé une deuxième fois comme toute valeur du fichier.
fn desktop_word(text: &str) -> String {
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted.replace('\\', "\\\\")
}

fn python_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

fn install_in(share: &Path, program: &Path) -> io::Result<()> {
    let write = |path: &str, bytes: &[u8], mode: u32| {
        let path = share.join(path);
        fs::create_dir_all(path.parent().unwrap_or(share))?;
        fs::write(&path, bytes)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(mode))
    };
    for file in FILES {
        // KDE exige que les menus d'un utilisateur soient exécutables.
        let mode = if file.0.starts_with("kio/") { 0o755 } else { 0o644 };
        write(file.0, content(file, program).as_bytes(), mode)?;
    }
    ICONS.iter().try_for_each(|(path, bytes)| write(path, bytes, 0o644))
}

fn remove_from(share: &Path) -> io::Result<()> {
    for path in FILES.iter().map(|f| f.0).chain(ICONS.map(|i| i.0)) {
        match fs::remove_file(share.join(path)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Absent, cet outil ne manque à personne : les bureaux récents relisent le dossier eux-mêmes.
fn update_menus() {
    let folder = glib::user_data_dir().join("applications");
    let _ = std::process::Command::new("update-desktop-database").arg("-q").arg(folder).status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_come_and_go() {
        let t = tempfile::TempDir::new().unwrap();
        fs::create_dir_all(t.path().join("applications")).unwrap();
        fs::write(t.path().join("applications/autre.desktop"), "à garder").unwrap();
        install_in(t.path(), Path::new("/chez moi/100 % $HOME/RARAR.AppImage")).unwrap();
        for (path, _) in FILES {
            let text = fs::read_to_string(t.path().join(path)).unwrap();
            assert!(!text.contains("@RARAR@") && text.contains("RARAR.AppImage"), "{path}");
        }
        let desktop = fs::read_to_string(t.path().join(FILES[0].0)).unwrap();
        assert!(desktop.contains(r#"Exec="/chez moi/100 %% \\$HOME/RARAR.AppImage" %F"#), "{desktop}");
        for (path, bytes) in ICONS {
            assert_eq!(fs::read(t.path().join(path)).unwrap(), bytes, "{path}");
        }
        remove_from(t.path()).unwrap();
        remove_from(t.path()).unwrap();
        for (path, _) in ICONS {
            assert!(!t.path().join(path).exists(), "{path}");
        }
        let left: Vec<_> = fs::read_dir(t.path().join("applications")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["autre.desktop"]);
    }

    /// Une version plus ancienne, au même endroit : un fichier ajouté ou modifié depuis doit être installé.
    #[test]
    fn older_menus_are_noticed() {
        let t = tempfile::TempDir::new().unwrap();
        let program = Path::new("/apps/RARAR.AppImage");
        for path in FILES.iter().map(|f| f.0).chain(ICONS.map(|i| i.0)) {
            install_in(t.path(), program).unwrap();
            assert!(is_current(t.path(), program));
            fs::write(t.path().join(path), "ancien").unwrap();
            assert!(!is_current(t.path(), program), "{path} modifié");
            fs::remove_file(t.path().join(path)).unwrap();
            assert!(!is_current(t.path(), program), "{path} absent");
        }
        install_in(t.path(), program).unwrap();
        assert!(!is_current(t.path(), Path::new("/ailleurs/RARAR.AppImage")));
    }

    /// GLib doit retrouver exactement le chemin de départ.
    #[test]
    fn unusual_program_paths_survive_quoting() {
        for path in ["/usr/bin/rarar-gtk", "/a b/c", "/a\"b", "/a$b`c", r"/a\b", "/é'x"] {
            let file = glib::KeyFile::new();
            let text = format!("[Desktop Entry]\nExec={} --zip\n", desktop_word(path));
            file.load_from_data(&text, glib::KeyFileFlags::NONE).unwrap();
            let line = file.string("Desktop Entry", "Exec").unwrap();
            let words = glib::shell_parse_argv(line.as_str()).unwrap();
            assert_eq!(words, [path, "--zip"], "{text}");
        }
    }
}
