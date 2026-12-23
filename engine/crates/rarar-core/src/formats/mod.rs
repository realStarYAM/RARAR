//! Chaque format sait faire deux choses : lister (`list`) et parcourir (`walk`).
//! Extraire, tester et prévisualiser sont des gestionnaires branchés sur le même parcours.

pub mod rar_fmt;
mod rar_sys;
pub mod sevenz_fmt;
pub mod tar_fmt;
pub mod zip_fmt;
pub mod zip_writer;

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::error::{Error, Result};
use crate::extractor::FileAttributes;
use crate::model::{ArchiveEntry, ArchiveFormat, ArchiveListing};
use crate::platform;
use crate::progress::{CancelToken, ProgressTracker};
use crate::security::normalize;

/// Entrée rencontrée pendant un parcours.
pub enum Item<'a> {
    Dir,
    Symlink(&'a str),
    /// Même contenu qu'une entrée précédente.
    Hardlink(&'a str),
    /// Entrée qu'aucun système de fichiers courant ne peut recréer (périphérique, tube…).
    Special,
}

pub trait Output: Write {
    /// Appelé une fois le contenu entier décodé et sa somme de contrôle vérifiée.
    fn finish(self: Box<Self>) -> Result<()>;
}

/// Ce que l'on fait des entrées d'une archive. Partagé entre threads.
pub trait Handler: Sync {
    fn wants(&self, path: &str) -> bool;
    fn item(&self, path: &str, item: Item<'_>, attributes: FileAttributes) -> Result<()>;
    /// `None` : ne pas décoder ce fichier.
    fn open<'s>(
        &'s self,
        path: &str,
        size: Option<u64>,
        attributes: FileAttributes,
    ) -> Result<Option<Box<dyn Output + 's>>>;
    /// Vrai quand la suite de l'archive n'a plus d'intérêt.
    fn satisfied(&self) -> bool {
        false
    }
}

pub struct Walk<'a> {
    pub archive: &'a Path,
    pub password: Option<&'a str>,
    pub threads: usize,
    pub handler: &'a dyn Handler,
    pub tracker: &'a ProgressTracker,
    pub cancel: &'a CancelToken,
}

impl Walk<'_> {
    /// Copie un flux décodé vers la sortie, en distinguant une archive abîmée
    /// d'un problème d'écriture.
    fn pump(&self, reader: &mut dyn Read, output: &mut dyn Write) -> Result<()> {
        let mut buf = vec![0u8; 128 * 1024];
        loop {
            self.cancel.check()?;
            let n = match reader.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(Error::decode(e)),
            };
            output.write_all(&buf[..n])?;
            self.tracker.inc_bytes(n as u64);
        }
    }

    fn copy_entry(
        &self,
        path: &str,
        size: Option<u64>,
        attributes: FileAttributes,
        reader: &mut dyn Read,
    ) -> Result<()> {
        self.tracker.set_current_file(path);
        if let Some(mut out) = self.handler.open(path, size, attributes)? {
            self.pump(reader, &mut *out)?;
            out.finish()?;
        } else if let Some(size) = size {
            self.tracker.inc_bytes(size);
        }
        self.tracker.inc_files(1);
        Ok(())
    }

    /// Lit la cible d'un lien symbolique stockée comme contenu de fichier.
    fn read_link(&self, path: &str, attributes: FileAttributes, reader: &mut dyn Read) -> Result<()> {
        let mut target = Vec::new();
        reader.take(4096).read_to_end(&mut target).map_err(Error::decode)?;
        let target = String::from_utf8_lossy(&target);
        self.handler.item(path, Item::Symlink(&target), attributes)
    }
}

/// `__MACOSX/` ne contient que des métadonnées ajoutées par l'Utilitaire d'archive.
pub fn is_mac_metadata(path: &str) -> bool {
    path == "__MACOSX" || path.starts_with("__MACOSX/")
}

pub fn matches_selection(path: &str, selected: &[String]) -> bool {
    selected.is_empty()
        || selected.iter().any(|s| {
            let s = s.trim_end_matches('/');
            path.strip_prefix(s).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
}

pub fn build_listing(
    archive: &Path,
    format: ArchiveFormat,
    solid: bool,
    entries: Vec<ArchiveEntry>,
) -> Result<ArchiveListing> {
    let folder_count = entries.iter().filter(|e| e.is_dir).count();
    let total_uncompressed = entries
        .iter()
        .filter(|e| !e.is_dir)
        .try_fold(0u64, |sum, e| Some(sum.saturating_add(e.size?)));
    Ok(ArchiveListing {
        archive_path: archive.to_path_buf(),
        format,
        format_label: format.label().to_owned(),
        archive_size: fs::metadata(archive).map_err(Error::file(archive))?.len(),
        total_uncompressed,
        file_count: entries.len() - folder_count,
        folder_count,
        has_encrypted_entries: entries.iter().any(|e| e.encrypted),
        solid,
        entries,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputKind {
    File,
    Dir,
    Symlink(String),
}

/// Élément du disque à mettre dans une archive.
#[derive(Debug, Clone)]
pub struct InputItem {
    pub disk_path: PathBuf,
    pub archive_path: String,
    pub kind: InputKind,
    pub size: u64,
    pub mode: u32,
    pub modified: i64,
}

pub struct Inputs {
    pub items: Vec<InputItem>,
    pub total_bytes: u64,
    pub file_count: u64,
    pub skipped: u64,
}

/// Dresse la liste des éléments à archiver. Les liens symboliques sont conservés tels quels,
/// les tubes et périphériques sont écartés (les ouvrir bloquerait).
pub fn collect_inputs(inputs: &[PathBuf], exclude_junk: bool) -> Result<Inputs> {
    if inputs.is_empty() {
        return Err(Error::InvalidInput("nothing to compress".into()));
    }
    let mut out = Inputs { items: Vec::new(), total_bytes: 0, file_count: 0, skipped: 0 };
    let mut seen = HashSet::new();

    for input in &expand_drives(inputs)? {
        fs::symlink_metadata(input).map_err(Error::file(input))?;
        // Chemin absolu, pour que « . » ou « ../x » aient un vrai nom.
        let input = match (input.parent(), input.file_name()) {
            (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
                fs::canonicalize(parent).map_err(Error::file(parent))?.join(name)
            }
            (Some(_), Some(name)) => std::env::current_dir().map_err(Error::Io)?.join(name),
            _ => fs::canonicalize(input).map_err(Error::file(input))?,
        };
        let base = input.parent().unwrap_or(&input).to_path_buf();
        // Deux éléments de même nom venant de dossiers différents restent tous les deux.
        let root_name = input.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let root = crate::extractor::unique_path(Path::new(&archive_name(&root_name)), |p| {
            seen.contains(p.to_string_lossy().as_ref())
        });
        let root = root.to_string_lossy().into_owned();

        let walk = WalkDir::new(&input).follow_links(false).sort_by_file_name().into_iter();
        for entry in walk.filter_entry(|e| !(exclude_junk && is_junk(&e.file_name().to_string_lossy()))) {
            let entry = entry.map_err(|e| {
                let path = e.path().map(Path::to_path_buf).unwrap_or_default();
                Error::File { path, source: e.into() }
            })?;
            let path = entry.path();
            let rel = path.strip_prefix(&base).unwrap_or(path);
            let tail = rel.components().skip(1).collect::<PathBuf>();
            let archive_path = match tail.as_os_str().is_empty() {
                true => root.clone(),
                false => format!("{root}/{}", archive_name(&tail.to_string_lossy())),
            };
            // `entry.metadata()` reprend sous Windows ce que dit la liste du dossier, parfois en retard sur le
            // fichier lui-même : sa taille y vaut encore zéro tant qu'un programme le garde ouvert.
            let meta = fs::symlink_metadata(path).map_err(Error::file(path))?;
            let kind = if meta.is_symlink() {
                let target = fs::read_link(path).map_err(Error::file(path))?;
                InputKind::Symlink(archive_separators(&target.to_string_lossy()))
            } else if meta.is_dir() {
                InputKind::Dir
            } else if meta.is_file() {
                InputKind::File
            } else {
                out.skipped += 1;
                continue;
            };
            let size = if kind == InputKind::File { meta.len() } else { 0 };
            seen.insert(archive_path.clone());
            out.total_bytes += size;
            out.file_count += u64::from(kind != InputKind::Dir);
            out.items.push(InputItem {
                disk_path: path.to_path_buf(),
                archive_path,
                kind,
                size,
                mode: platform::unix_mode(&meta),
                modified: platform::modified(&meta),
            });
        }
    }
    if out.items.is_empty() {
        return Err(Error::InvalidInput("nothing to compress".into()));
    }
    Ok(out)
}

/// Nom d'entrée : séparateur `/` et accents composés (NFC), que Windows affiche correctement.
fn archive_name(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    archive_separators(name).nfc().collect()
}

fn archive_separators(path: &str) -> String {
    if cfg!(windows) { path.replace('\\', "/") } else { path.to_owned() }
}

/// Un disque entier (`E:\`, `/`) n'a pas de nom : on prend ce qu'il contient.
fn expand_drives(inputs: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut out = Vec::with_capacity(inputs.len());
    for input in inputs {
        if !input.has_root() || input.file_name().is_some() {
            out.push(input.clone());
            continue;
        }
        let mut items = Vec::new();
        for item in fs::read_dir(input).map_err(Error::file(input))? {
            items.push(item.map_err(Error::file(input))?.path());
        }
        items.retain(|p| !p.file_name().is_some_and(|n| is_drive_service(&n.to_string_lossy())));
        items.sort();
        out.extend(items);
    }
    Ok(out)
}

/// Dossiers de Windows, illisibles même pour le propriétaire du disque.
fn is_drive_service(name: &str) -> bool {
    ["System Volume Information", "$RECYCLE.BIN"].iter().any(|s| s.eq_ignore_ascii_case(name))
}

fn is_junk(name: &str) -> bool {
    matches!(
        name,
        ".DS_Store" | "__MACOSX" | ".Spotlight-V100" | ".Trashes" | ".fseventsd" | "Thumbs.db" | "desktop.ini"
    ) || name.starts_with("._")
}

/// Nettoie un chemin d'archive pour l'affichage ; `None` pour la racine et les chemins refusés.
pub fn listable(raw: &str) -> Option<String> {
    normalize(raw).ok().filter(|p| !p.is_empty())
}
