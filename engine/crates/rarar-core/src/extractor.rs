//! Écrit sur le disque ce que les formats décodent.
//!
//! Tout passe par ici : contrôle des chemins, conflits de noms, permissions, dates, quarantaine,
//! et retour en arrière si l'opération échoue. Un fichier n'apparaît sous son vrai nom qu'une
//! fois complet et vérifié.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::error::{Error, Marker, Result};
use crate::platform;
use crate::security::link_stays_inside;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    /// « rapport.pdf » devient « rapport 2.pdf ». Ne détruit jamais rien.
    #[default]
    KeepBoth,
    Overwrite,
    Skip,
    Fail,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FileAttributes {
    pub mode: Option<u32>,
    pub modified: Option<i64>,
}

#[derive(Default)]
struct State {
    /// Dossiers dont on a vérifié qu'ils sont bien dans la destination.
    verified: HashSet<PathBuf>,
    created_dirs: Vec<PathBuf>,
    /// Même contenu que `created_dirs`, pour une recherche immédiate.
    created_dir_set: HashSet<PathBuf>,
    created_files: Vec<PathBuf>,
    /// Noms attribués, pour que deux threads ne visent pas le même.
    claimed: HashSet<PathBuf>,
    links: Vec<(String, String)>,
    hardlinks: Vec<(String, String)>,
    dir_attributes: Vec<(PathBuf, FileAttributes)>,
}

pub struct Extractor {
    root: PathBuf,
    canonical_root: PathBuf,
    policy: ConflictPolicy,
    quarantine: Option<Vec<u8>>,
    counter: AtomicU64,
    skipped: AtomicU64,
    state: Mutex<State>,
}

impl Extractor {
    pub fn new(root: &Path, policy: ConflictPolicy, archive: &Path) -> Result<Self> {
        let mut state = State::default();
        create_dirs(root, &mut state.created_dirs)?;
        let canonical_root = fs::canonicalize(root).map_err(Error::file(root))?;
        state.verified.insert(root.to_path_buf());
        Ok(Self {
            root: root.to_path_buf(),
            canonical_root,
            policy,
            quarantine: platform::quarantine_of(archive),
            counter: AtomicU64::new(0),
            skipped: AtomicU64::new(0),
            state: Mutex::new(state),
        })
    }

    /// La racine vient d'être créée pour cette extraction : un échec doit aussi la retirer.
    pub fn owning_root(self) -> Self {
        let root = self.root.clone();
        self.state().created_dirs.insert(0, root);
        self
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn skipped(&self) -> u64 {
        self.skipped.load(Ordering::Relaxed)
    }

    pub fn has_files(&self) -> bool {
        !self.state().created_files.is_empty()
    }

    pub fn skip(&self) {
        self.skipped.fetch_add(1, Ordering::Relaxed);
    }

    /// Prépare un dossier et vérifie qu'aucun lien déjà présent ne le fait sortir
    /// de la destination.
    fn prepare_dir(&self, dir: &Path, entry: &str) -> Result<()> {
        let mut state = self.state();
        if state.verified.contains(dir) {
            return Ok(());
        }
        let existing = dir.ancestors().find(|p| p.symlink_metadata().is_ok()).unwrap_or(dir);
        let real = fs::canonicalize(existing).map_err(Error::file(existing))?;
        if !real.starts_with(&self.canonical_root) {
            return Err(Error::UnsafePath {
                entry: entry.to_owned(),
                reason: "a link in the destination leads outside of it".into(),
            });
        }
        let before = state.created_dirs.len();
        create_dirs(dir, &mut state.created_dirs)?;
        let new: Vec<_> = state.created_dirs[before..].to_vec();
        state.created_dir_set.extend(new);
        state.verified.insert(dir.to_path_buf());
        Ok(())
    }

    pub fn add_dir(&self, rel: &str, attributes: FileAttributes) -> Result<()> {
        let path = platform::disk_path(&self.root, rel);
        self.prepare_dir(&path, rel)?;
        let mut state = self.state();
        // On ne modifie pas un dossier qui existait avant nous.
        if state.created_dir_set.contains(&path) {
            state.dir_attributes.push((path, attributes));
        }
        Ok(())
    }

    /// Les liens sont créés à la toute fin : aucun fichier ne peut donc être écrit à travers eux.
    pub fn add_symlink(&self, rel: &str, target: &str) {
        if link_stays_inside(rel, target) {
            self.state().links.push((rel.to_owned(), target.to_owned()));
        } else {
            self.skip();
        }
    }

    pub fn add_hardlink(&self, rel: &str, source: &str) {
        self.state().hardlinks.push((rel.to_owned(), source.to_owned()));
    }

    /// Ouvre un fichier en écriture. `None` : le conflit demande de l'ignorer.
    pub fn open(&self, rel: &str, attributes: FileAttributes) -> Result<Option<PendingFile<'_>>> {
        let target = platform::disk_path(&self.root, rel);
        let parent = target.parent().unwrap_or(&self.root).to_path_buf();
        self.prepare_dir(&parent, rel)?;
        if target.symlink_metadata().is_ok() {
            match self.policy {
                ConflictPolicy::Skip => {
                    self.skip();
                    return Ok(None);
                }
                ConflictPolicy::Fail => {
                    return Err(Error::AlreadyExists(target.display().to_string()));
                }
                ConflictPolicy::KeepBoth | ConflictPolicy::Overwrite => {}
            }
        }
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".rarar-{}-{n}.part", std::process::id()));
        let file = File::create_new(&temp).map_err(Error::file(&target))?;
        Ok(Some(PendingFile {
            owner: self,
            writer: Some(BufWriter::with_capacity(256 * 1024, file)),
            temp,
            target,
            attributes,
        }))
    }

    /// Choisit le nom définitif et le réserve.
    fn claim(&self, target: &Path) -> Option<PathBuf> {
        let mut state = self.state();
        let taken = |state: &State, p: &Path| {
            state.claimed.contains(&claim_key(p)) || p.symlink_metadata().is_ok()
        };
        let chosen = if !taken(&state, target) {
            target.to_path_buf()
        } else if self.policy == ConflictPolicy::Overwrite && !target.is_dir() {
            // Un lien symbolique est remplacé, jamais suivi : `rename` agit sur le lien lui-même.
            return Some(target.to_path_buf());
        } else if self.policy == ConflictPolicy::Skip {
            return None;
        } else {
            unique_path(target, |p| taken(&state, p))
        };
        state.claimed.insert(claim_key(&chosen));
        state.created_files.push(chosen.clone());
        Some(chosen)
    }

    fn finalize(&self, path: &Path, attributes: FileAttributes, is_dir: bool) {
        if let Some(q) = &self.quarantine {
            platform::set_quarantine(path, q);
        }
        if let Some(mode) = attributes.mode {
            let _ = platform::set_mode(path, mode, is_dir);
        }
        if let Some(secs) = attributes.modified {
            let _ = platform::set_modified(path, secs);
        }
    }

    /// Termine l'extraction : liens, puis attributs des dossiers, du plus profond au moins profond.
    pub fn finish(&self) -> Result<()> {
        let (links, hardlinks, mut dirs, created) = {
            let mut s = self.state();
            (
                std::mem::take(&mut s.links),
                std::mem::take(&mut s.hardlinks),
                std::mem::take(&mut s.dir_attributes),
                s.created_dirs.clone(),
            )
        };
        for (rel, source) in hardlinks {
            let (target, source) = (platform::disk_path(&self.root, &rel), platform::disk_path(&self.root, &source));
            let safe = source.symlink_metadata().is_ok_and(|m| m.is_file())
                && source.parent().is_some_and(|p| self.state().verified.contains(p));
            if let Some(parent) = target.parent() {
                self.prepare_dir(parent, &rel)?;
            }
            match self.claim(&target) {
                // Une copie plutôt qu'un lien dur : modifier l'un ne doit pas modifier l'autre.
                // Sur APFS la copie est un clone, elle ne coûte pas d'espace.
                Some(path) if safe => {
                    // `copy` écrirait à travers un lien symbolique existant.
                    let _ = fs::remove_file(&path);
                    fs::copy(&source, &path).map_err(Error::file(&path))?;
                }
                _ => self.skip(),
            }
        }
        // Le dernier lien créé à chaque emplacement.
        let mut made = BTreeMap::new();
        for (rel, link_target) in links {
            let target = platform::disk_path(&self.root, &rel);
            if let Some(parent) = target.parent() {
                self.prepare_dir(parent, &rel)?;
            }
            let Some(path) = self.claim(&target) else {
                self.skip();
                continue;
            };
            if self.policy == ConflictPolicy::Overwrite
                && path.symlink_metadata().is_ok_and(|m| !m.is_dir())
            {
                let _ = platform::remove_file_or_link(&path);
            }
            match platform::symlink(&link_target, &path) {
                Ok(()) => drop(made.insert(path, link_target)),
                Err(e) if e.kind() == io::ErrorKind::Unsupported => self.skip(),
                Err(e) => return Err(Error::file(&path)(e)),
            }
        }
        // Corriger un lien peut révéler que ceux qui passent par lui mènent aussi à un dossier. Windows ne suit
        // pas plus de 63 liens à la fois : inutile d'aller au-delà.
        for _ in 0..63 {
            let before = made.len();
            let mut failure = None;
            made.retain(|path, target| match platform::retype_symlink(target, path) {
                Ok(remade) => !remade,
                Err(e) => {
                    failure.get_or_insert_with(|| Error::file(path)(e));
                    false
                }
            });
            if let Some(e) = failure {
                return Err(e);
            }
            if made.len() == before {
                break;
            }
        }
        if let Some(q) = &self.quarantine {
            created.iter().for_each(|d| platform::set_quarantine(d, q));
        }
        dirs.sort_by_key(|(p, _)| std::cmp::Reverse(p.components().count()));
        for (path, attributes) in dirs {
            self.finalize(&path, attributes, true);
        }
        Ok(())
    }

    /// Retire tout ce que cette extraction a créé, et rien d'autre.
    pub fn rollback(&self) {
        let state = self.state();
        for file in &state.created_files {
            let _ = platform::remove_file_or_link(file);
        }
        for dir in state.created_dirs.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
    }
}

/// Fichier en cours d'écriture sous un nom provisoire, supprimé s'il n'est pas terminé.
pub struct PendingFile<'a> {
    owner: &'a Extractor,
    writer: Option<BufWriter<File>>,
    temp: PathBuf,
    target: PathBuf,
    attributes: FileAttributes,
}

impl PendingFile<'_> {
    pub fn finish(mut self) -> Result<()> {
        if let Some(mut w) = self.writer.take() {
            w.flush().map_err(Error::file(&self.target))?;
        }
        let Some(path) = self.owner.claim(&self.target) else {
            self.owner.skip();
            return Ok(());
        };
        self.owner.finalize(&self.temp, self.attributes, false);
        platform::rename(&self.temp, &path).map_err(Error::file(&path))?;
        self.temp.clear();
        Ok(())
    }
}

impl Write for PendingFile<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_all(buf)?;
        Ok(buf.len())
    }

    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        let Some(w) = self.writer.as_mut() else { return Err(io::ErrorKind::BrokenPipe.into()) };
        w.write_all(buf)
            .map_err(|e| Marker::Sink(Box::new(Error::file(&self.target)(e))).io())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.as_mut().map_or(Ok(()), |w| w.flush())
    }
}

impl Drop for PendingFile<'_> {
    fn drop(&mut self) {
        if !self.temp.as_os_str().is_empty() {
            drop(self.writer.take().map(BufWriter::into_parts));
            let _ = fs::remove_file(&self.temp);
        }
    }
}

/// Windows ne distingue pas « A.txt » de « a.txt » : le second écraserait le premier.
fn claim_key(path: &Path) -> PathBuf {
    if cfg!(windows) { path.to_string_lossy().to_lowercase().into() } else { path.to_path_buf() }
}

/// Crée les dossiers manquants et les note, du plus haut au plus profond.
fn create_dirs(dir: &Path, created: &mut Vec<PathBuf>) -> Result<()> {
    let missing: Vec<&Path> = dir.ancestors().take_while(|p| !p.exists()).collect();
    for path in missing.into_iter().rev() {
        if path.as_os_str().is_empty() {
            continue;
        }
        match fs::create_dir(path) {
            Ok(()) => created.push(path.to_path_buf()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => {}
            Err(e) => return Err(Error::file(path)(e)),
        }
    }
    Ok(())
}

/// Crée quelque chose sous le premier nom libre : « nom », « nom 2 »… `make` doit échouer avec
/// `AlreadyExists` si le nom vient d'être pris par un autre travail ; on essaie alors le suivant.
pub fn claim_unique(target: &Path, mut make: impl FnMut(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    for _ in 0..1000 {
        let path = unique_path(target, |p| p.symlink_metadata().is_ok());
        match make(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            result => return result.map(|()| path),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// « nom.ext », « nom 2.ext », « nom 3.ext »… Les extensions doubles restent entières.
pub fn unique_path(target: &Path, taken: impl Fn(&Path) -> bool) -> PathBuf {
    if !taken(target) {
        return target.to_path_buf();
    }
    let name = target.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let lower = name.to_ascii_lowercase();
    let split = [".tar.gz", ".tar.zst"]
        .iter()
        .find(|s| lower.ends_with(**s) && name.len() > s.len())
        .map(|s| name.len() - s.len())
        .or_else(|| name.rfind('.').filter(|&i| i > 0))
        .unwrap_or(name.len());
    let (stem, ext) = name.split_at(split);
    (2u64..)
        .map(|n| target.with_file_name(format!("{stem} {n}{ext}")))
        .find(|p| !taken(p))
        .unwrap_or_else(|| target.to_path_buf())
}
