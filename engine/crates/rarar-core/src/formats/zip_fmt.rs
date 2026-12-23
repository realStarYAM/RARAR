//! Lecture des ZIP, en parallèle. Dérivé de RustyRAR (© Sujalx7, MIT).

use chrono::{Local, NaiveDate, TimeZone};
use rayon::prelude::*;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use zip::extra_fields::ExtraField;
use zip::result::ZipError;
use zip::{ZipArchive, read::ZipReadOptions};

use super::{Item, Walk, build_listing, is_mac_metadata, listable};
use crate::error::{Error, Result};
use crate::extractor::FileAttributes;
use crate::model::{ArchiveEntry, ArchiveFormat, ArchiveListing};
use crate::platform::{SharedFile, from_filetime, worker_pool};
use crate::security::normalize;

fn open(path: &Path) -> Result<ZipArchive<SharedFile>> {
    ZipArchive::new(SharedFile::open(path).map_err(Error::file(path))?).map_err(|e| zip_error(e, false))
}

pub fn list(path: &Path) -> Result<ArchiveListing> {
    let mut archive = open(path)?;
    let mut entries = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        // Lecture « brute » : ni déchiffrement ni décompression, donc pas de mot de passe.
        let entry = archive.by_index_raw(i).map_err(|e| zip_error(e, false))?;
        let name = entry.name().map_err(|e| zip_error(e, false))?;
        let Some(path) = listable(&name).filter(|p| !is_mac_metadata(p)) else { continue };
        entries.push(ArchiveEntry {
            path,
            is_dir: entry.is_dir(),
            is_link: entry.is_symlink(),
            size: Some(entry.size()),
            compressed_size: Some(entry.compressed_size()),
            modified: modified(&entry),
            encrypted: entry.encrypted(),
            method: Some(entry.compression().to_string()),
            crc32: Some(entry.crc32()),
        });
    }
    build_listing(path, ArchiveFormat::Zip, false, entries)
}

struct Job {
    index: usize,
    path: String,
    size: u64,
    link: bool,
    attributes: FileAttributes,
}

pub fn walk(w: &Walk<'_>) -> Result<()> {
    let mut archive = open(w.archive)?;
    let mut jobs = Vec::new();
    let mut encrypted = false;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(|e| zip_error(e, false))?;
        let path = normalize(&entry.name().map_err(|e| zip_error(e, false))?)?;
        if path.is_empty() || is_mac_metadata(&path) || !w.handler.wants(&path) {
            continue;
        }
        let attributes = FileAttributes {
            // Un ZIP créé sous Windows n'a pas de mode Unix : on garde alors celui par défaut.
            mode: entry.unix_mode().filter(|m| m & 0o777 != 0),
            modified: modified(&entry),
        };
        if entry.is_dir() {
            w.handler.item(&path, Item::Dir, attributes)?;
            continue;
        }
        encrypted |= entry.encrypted();
        jobs.push(Job { index, path, size: entry.size(), link: entry.is_symlink(), attributes });
    }
    if encrypted && w.password.is_none() {
        return Err(Error::PasswordRequired);
    }
    w.tracker.set_totals(jobs.len() as u64, jobs.iter().map(|j| j.size).sum());

    // Les plus gros d'abord : sinon un gros fichier entamé en dernier occuperait un seul cœur.
    jobs.sort_by_key(|j| std::cmp::Reverse(j.size));
    let failed = AtomicBool::new(false);
    let result = worker_pool(w.threads)?.install(|| {
        jobs.par_iter().with_max_len(1).try_for_each_init(
            || archive.clone(),
            |archive, job| {
                if failed.load(Ordering::Relaxed) {
                    return Ok(());
                }
                extract_one(w, archive, job).inspect_err(|_| failed.store(true, Ordering::Relaxed))
            },
        )
    });
    // Après une annulation, une erreur secondaire peut arriver la première.
    w.cancel.check().and(result)
}

fn extract_one(w: &Walk<'_>, archive: &mut ZipArchive<SharedFile>, job: &Job) -> Result<()> {
    w.cancel.check()?;
    let options = ZipReadOptions::new().password(w.password.map(str::as_bytes));
    let has_password = w.password.is_some();
    let mut entry = archive
        .by_index_with_options(job.index, options)
        .map_err(|e| zip_error(e, has_password))?;
    let weak = entry.encrypted();
    if job.link {
        w.read_link(&job.path, job.attributes, &mut entry)?;
        w.tracker.inc_files(1);
        return Ok(());
    }
    w.copy_entry(&job.path, Some(job.size), job.attributes, &mut entry).map_err(|e| match e {
        // L'ancien chiffrement ZIP ne vérifie qu'un octet du mot de passe : une fois sur 256,
        // un mauvais mot de passe ne se voit qu'à la somme de contrôle.
        Error::Corrupt(_) if weak => Error::InvalidPassword,
        e => e,
    })
}

fn modified<R: std::io::Read>(entry: &zip::read::ZipFile<'_, R>) -> Option<i64> {
    let unix = entry.extra_data_fields().find_map(|f| match f {
        ExtraField::ExtendedTimestamp(t) => t.mod_time().map(|t| i64::from(t as i32)),
        // Écrit par 7-Zip et WinRAR.
        ExtraField::Ntfs(t) if t.mtime() != 0 => Some(from_filetime(t.mtime())),
        _ => None,
    });
    if let Some(t) = unix.or_else(|| old_unix_time(&entry.extra_data()?)) {
        return Some(t);
    }
    let d = entry.last_modified()?;
    let naive = NaiveDate::from_ymd_opt(d.year().into(), d.month().into(), d.day().into())?
        .and_hms_opt(d.hour().into(), d.minute().into(), d.second().into())?;
    // Les dates DOS sont en heure locale.
    Local.from_local_datetime(&naive).earliest().map(|t| t.timestamp())
}

/// Ancien champ d'Info-ZIP (0x5855 : accès, modification), le seul qu'écrive le Finder.
fn old_unix_time(mut extra: &[u8]) -> Option<i64> {
    while let [a, b, c, d, rest @ ..] = extra {
        let len = usize::from(u16::from_le_bytes([*c, *d]));
        let field = rest.get(..len)?;
        if [*a, *b] == *b"UX" {
            return Some(i32::from_le_bytes(field.get(4..8)?.try_into().ok()?).into());
        }
        extra = &rest[len..];
    }
    None
}

fn zip_error(e: ZipError, has_password: bool) -> Error {
    match e {
        ZipError::Io(e) => Error::decode(e),
        ZipError::InvalidPassword => Error::InvalidPassword,
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) if has_password => {
            Error::InvalidPassword
        }
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => Error::PasswordRequired,
        ZipError::UnsupportedArchive(m) => Error::Unsupported(m.into()),
        ZipError::CompressionMethodNotSupported(m) => {
            Error::Unsupported(format!("ZIP compression method {m}"))
        }
        e => Error::Corrupt(e.to_string()),
    }
}
