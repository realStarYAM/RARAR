//! L'archive ouverte : arborescence, dossier affiché, recherche et tri.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::PathBuf;

use gtk::glib;
use rarar_core::{ArchiveEntry, ArchiveListing};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::text;

/// Un fichier ou un dossier de l'archive, tel qu'affiché.
#[derive(Debug, Clone, Default)]
pub struct Item {
    /// Chemin complet dans l'archive.
    pub id: String,
    pub is_folder: bool,
    pub is_link: bool,
    pub size: Option<u64>,
    pub packed: Option<u64>,
    pub modified: Option<i64>,
    pub encrypted: bool,
}

impl Item {
    pub fn name(&self) -> &str {
        self.id.rsplit('/').next().unwrap_or(&self.id)
    }

    pub fn parent(&self) -> &str {
        parent_of(&self.id)
    }

    pub fn date(&self, format: &str) -> Option<String> {
        let date = glib::DateTime::from_unix_local(self.modified?).ok()?;
        date.format(format).ok().map(Into::into)
    }
}

pub fn parent_of(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

/// Arborescence reconstruite à partir de la liste à plat du moteur.
#[derive(Debug, Default)]
pub struct Tree {
    pub all: Vec<Item>,
    children: HashMap<String, Vec<usize>>,
}

impl Tree {
    pub fn new(entries: &[ArchiveEntry]) -> Self {
        let mut all: Vec<Item> = Vec::with_capacity(entries.len());
        let mut index: HashMap<String, usize> = HashMap::with_capacity(entries.len());

        // Beaucoup d'archives ne déclarent pas leurs dossiers : on les déduit des chemins.
        fn add_folder(all: &mut Vec<Item>, index: &mut HashMap<String, usize>, mut path: &str) {
            while !path.is_empty() && !index.contains_key(path) {
                index.insert(path.to_owned(), all.len());
                all.push(Item { id: path.to_owned(), is_folder: true, size: Some(0), ..Item::default() });
                path = parent_of(path);
            }
        }

        for e in entries {
            if e.is_dir {
                add_folder(&mut all, &mut index, &e.path);
                if let Some(&i) = index.get(&e.path) {
                    all[i].modified = e.modified;
                }
                continue;
            }
            if index.contains_key(&e.path) {
                continue;
            }
            index.insert(e.path.clone(), all.len());
            all.push(Item {
                id: e.path.clone(),
                is_folder: false,
                is_link: e.is_link,
                size: e.size,
                packed: e.compressed_size,
                modified: e.modified,
                encrypted: e.encrypted,
            });
            let mut parent = parent_of(&e.path);
            add_folder(&mut all, &mut index, parent);
            while !parent.is_empty() {
                let folder = &mut all[index[parent]];
                if folder.is_folder {
                    folder.size = Some(folder.size.unwrap_or(0).saturating_add(e.size.unwrap_or(0)));
                    if let Some(packed) = e.compressed_size {
                        folder.packed = Some(folder.packed.unwrap_or(0).saturating_add(packed));
                    }
                }
                parent = parent_of(parent);
            }
        }
        let mut children: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, item) in all.iter().enumerate() {
            children.entry(item.parent().to_owned()).or_default().push(i);
        }
        Self { all, children }
    }

    pub fn contents(&self, folder: &str) -> Vec<&Item> {
        self.children.get(folder).map(|c| c.iter().map(|&i| &self.all[i]).collect()).unwrap_or_default()
    }

    /// Cherche dans ce dossier et ses sous-dossiers, sans tenir compte des accents ni de la casse.
    fn search(&self, text: &str, folder: &str) -> Vec<&Item> {
        let text = fold(text);
        let inside = |id: &str| folder.is_empty() || id.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
        self.all.iter().filter(|i| inside(&i.id) && fold(i.name()).contains(&text)).collect()
    }
}

fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.nfd().filter(|&c| !is_combining_mark(c)).flat_map(char::to_lowercase).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    Size,
    Packed,
    Modified,
}

pub struct Archive {
    pub path: PathBuf,
    pub listing: ArchiveListing,
    pub tree: Tree,
    /// Retenu seulement tant que l'archive est ouverte, jamais enregistré.
    pub password: Option<String>,
    pub folder: String,
    pub search: String,
    pub sort: Sort,
    pub descending: bool,
}

impl Archive {
    pub fn new(path: PathBuf, listing: ArchiveListing, tree: Tree, password: Option<String>) -> Self {
        Self {
            path,
            listing,
            tree,
            password,
            folder: String::new(),
            search: String::new(),
            sort: Sort::Name,
            descending: false,
        }
    }

    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn is_locked(&self) -> bool {
        self.listing.has_encrypted_entries && self.password.is_none()
    }

    pub fn is_searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    pub fn summary(&self) -> String {
        let l = &self.listing;
        let mut parts = vec![
            l.format_label.clone(),
            text::files(l.file_count as u64),
            text::size(l.total_uncompressed.unwrap_or(l.archive_size)),
        ];
        if l.has_encrypted_entries {
            parts.push("chiffrée".into());
        }
        parts.join("  ·  ")
    }

    /// Dossiers traversés, de la racine au dossier affiché : (nom, chemin).
    pub fn path_parts(&self) -> Vec<(String, String)> {
        let mut parts = vec![(self.name(), String::new())];
        let mut path = String::new();
        for name in self.folder.split('/').filter(|n| !n.is_empty()) {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(name);
            parts.push((name.to_owned(), path.clone()));
        }
        parts
    }

    /// Ce que la liste affiche. Les dossiers restent groupés en tête, quel que soit le tri.
    pub fn rows(&self) -> Vec<Item> {
        let items = match self.search.trim() {
            "" => self.tree.contents(&self.folder),
            text => self.tree.search(text, &self.folder),
        };
        // « page 2 » avant « page 10 », comme dans les gestionnaires de fichiers.
        let mut keyed: Vec<_> = items.into_iter().map(|i| (glib::FilenameCollationKey::from(i.name()), i)).collect();
        keyed.sort_by(|(ka, a), (kb, b)| {
            let order = match self.sort {
                Sort::Name => ka.cmp(kb),
                Sort::Size => a.size.cmp(&b.size),
                Sort::Packed => a.packed.cmp(&b.packed),
                Sort::Modified => a.modified.cmp(&b.modified),
            };
            let order = if self.descending { order.reverse() } else { order };
            b.is_folder.cmp(&a.is_folder).then(order).then_with(|| match self.sort {
                Sort::Name => Ordering::Equal,
                _ => ka.cmp(kb),
            })
        });
        keyed.into_iter().map(|(_, i)| i.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rarar_core::ArchiveFormat;

    fn entry(path: &str, size: Option<u64>, is_dir: bool, modified: Option<i64>) -> ArchiveEntry {
        ArchiveEntry {
            path: path.into(),
            is_dir,
            is_link: false,
            size,
            compressed_size: size,
            modified,
            encrypted: false,
            method: None,
            crc32: None,
        }
    }

    fn file(path: &str, size: u64) -> ArchiveEntry {
        entry(path, Some(size), false, None)
    }

    fn archive(entries: Vec<ArchiveEntry>) -> Archive {
        let listing = ArchiveListing {
            archive_path: "/a/x.zip".into(),
            format: ArchiveFormat::Zip,
            format_label: "ZIP".into(),
            archive_size: 10,
            total_uncompressed: Some(20),
            file_count: entries.len(),
            folder_count: 0,
            has_encrypted_entries: false,
            solid: false,
            entries: Vec::new(),
        };
        Archive::new("/a/x.zip".into(), listing, Tree::new(&entries), None)
    }

    fn names(a: &Archive) -> Vec<String> {
        a.rows().iter().map(|i| i.name().to_owned()).collect()
    }

    #[test]
    fn missing_folders_are_rebuilt() {
        let a = archive(vec![file("a/b/c.txt", 5), file("a/d.txt", 7), entry("a", None, true, Some(1_700_000_000))]);
        let rows = a.rows();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].is_folder && rows[0].modified.is_some());
        assert_eq!(rows[0].size, Some(12));
        assert_eq!(a.tree.contents("a").len(), 2);
    }

    #[test]
    fn a_file_used_as_a_folder_does_not_crash() {
        let a = archive(vec![file("a", 1), file("a/b", 2), file("a", 3)]);
        assert_eq!(names(&a), ["a"]);
    }

    #[test]
    fn search_ignores_case_and_accents() {
        let mut a = archive(vec![file("été/Résumé.txt", 1), file("autre.txt", 1)]);
        a.search = "resume".into();
        assert_eq!(names(&a), ["Résumé.txt"]);
        assert_eq!(a.rows()[0].parent(), "été");
        a.folder = "ét".into();
        assert!(names(&a).is_empty(), "un dossier au nom voisin n'est pas concerné");
    }

    #[test]
    fn navigation_and_sorting() {
        let mut a = archive(vec![file("page 10.txt", 1), file("page 2.txt", 9), file("dossier/x.txt", 3)]);
        assert_eq!(names(&a), ["dossier", "page 2.txt", "page 10.txt"]);
        a.sort = Sort::Size;
        assert_eq!(names(&a), ["dossier", "page 10.txt", "page 2.txt"]);
        a.descending = true;
        assert_eq!(names(&a), ["dossier", "page 2.txt", "page 10.txt"]);
        a.folder = "dossier".into();
        assert_eq!(names(&a), ["x.txt"]);
        let parts: Vec<_> = a.path_parts().into_iter().map(|p| p.0).collect();
        assert_eq!(parts, ["x.zip", "dossier"]);
    }

    #[test]
    fn large_archives_stay_fast() {
        let entries = (0..100_000).map(|i| file(&format!("d{}/s{}/f{i}.txt", i % 300, i % 7), 1)).collect();
        let start = std::time::Instant::now();
        let mut a = archive(entries);
        a.search = "f9999".into();
        assert_eq!(a.rows().len(), 11);
        assert!(start.elapsed().as_secs() < 3);
    }
}
