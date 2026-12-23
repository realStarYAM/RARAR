//! Point d'entrée des opérations. Dérivé de RustyRAR (© Sujalx7, MIT).

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::detect::{archive_folder_stem, detect_format};
use crate::error::{Error, Marker, Result};
use crate::extractor::{Extractor, FileAttributes, PendingFile, claim_unique};
use crate::formats::{
    Handler, Item, Output, Walk, collect_inputs, matches_selection, rar_fmt, sevenz_fmt, tar_fmt,
    zip_fmt, zip_writer,
};
use crate::model::{
    ArchiveFormat, ArchiveListing, CreateOptions, ExtractOptions, ExtractTarget, OperationSummary,
    PreviewContent,
};
use crate::platform::{boost_current_thread, rename_new, thread_count};
use crate::preview::{build_preview, max_preview_bytes_for_entry};
use crate::progress::{CancelToken, ProgressTracker};

fn non_empty(password: Option<&str>) -> Option<&str> {
    password.filter(|p| !p.is_empty())
}

/// Contenu d'une archive, sans rien extraire.
pub fn list_archive(path: &Path, password: Option<&str>) -> Result<ArchiveListing> {
    let password = non_empty(password);
    match readable_format(path)? {
        ArchiveFormat::Zip => zip_fmt::list(path),
        ArchiveFormat::SevenZ => sevenz_fmt::list(path, password),
        ArchiveFormat::Rar => rar_fmt::list(path, password),
        format => tar_fmt::list(path, format),
    }
}

/// Un fichier absent ou protégé doit donner cette erreur-là, pas « format inconnu ».
fn readable_format(path: &Path) -> Result<ArchiveFormat> {
    File::open(path).map_err(Error::file(path))?;
    detect_format(path)
}

fn walk(w: &Walk<'_>) -> Result<ArchiveFormat> {
    boost_current_thread();
    w.cancel.check()?;
    let format = readable_format(w.archive)?;
    match format {
        ArchiveFormat::Zip => zip_fmt::walk(w),
        ArchiveFormat::SevenZ => sevenz_fmt::walk(w),
        ArchiveFormat::Rar => rar_fmt::walk(w),
        format => tar_fmt::walk(w, format),
    }?;
    Ok(format)
}

struct ExtractHandler<'a> {
    extractor: Extractor,
    selected: &'a [String],
    single_file: bool,
}

impl Output for PendingFile<'_> {
    fn finish(self: Box<Self>) -> Result<()> {
        PendingFile::finish(*self)
    }
}

impl Handler for ExtractHandler<'_> {
    fn wants(&self, path: &str) -> bool {
        matches_selection(path, self.selected)
    }

    fn item(&self, path: &str, item: Item<'_>, attributes: FileAttributes) -> Result<()> {
        match item {
            Item::Dir => self.extractor.add_dir(path, attributes)?,
            Item::Symlink(target) => self.extractor.add_symlink(path, target),
            Item::Hardlink(source) => self.extractor.add_hardlink(path, source),
            Item::Special => self.extractor.skip(),
        }
        Ok(())
    }

    fn open<'s>(
        &'s self,
        path: &str,
        _size: Option<u64>,
        attributes: FileAttributes,
    ) -> Result<Option<Box<dyn Output + 's>>> {
        Ok(self.extractor.open(path, attributes)?.map(|f| Box::new(f) as Box<dyn Output + 's>))
    }

    fn satisfied(&self) -> bool {
        self.single_file && self.extractor.has_files()
    }
}

/// Extrait tout ou partie d'une archive. En cas d'échec ou d'annulation, retire ce qui a été créé.
pub fn extract_archive(
    o: &ExtractOptions,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let parent = o.archive_path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let stem = archive_folder_stem(&o.archive_path);
    readable_format(&o.archive_path)?;
    let root = match &o.target {
        ExtractTarget::Here => parent.to_path_buf(),
        ExtractTarget::ToFolder => parent.join(&stem),
        ExtractTarget::Custom(dir) => dir.clone(),
        ExtractTarget::Smart(dir) => {
            fs::create_dir_all(dir).map_err(Error::file(dir))?;
            let wanted = dir.join(&stem);
            claim_unique(&wanted, |p| fs::create_dir(p)).map_err(Error::file(&wanted))?
        }
    };

    let mut extractor = Extractor::new(&root, o.conflict, &o.archive_path)?;
    if matches!(o.target, ExtractTarget::Smart(_)) {
        extractor = extractor.owning_root();
    }
    let handler = ExtractHandler {
        extractor,
        selected: &o.selected_entries,
        single_file: o.single_file,
    };
    let run = walk(&Walk {
        archive: &o.archive_path,
        password: non_empty(o.password.as_deref()),
        threads: thread_count(o.threads),
        handler: &handler,
        tracker,
        cancel,
    })
    .and_then(|format| cancel.check().and_then(|()| handler.extractor.finish()).map(|()| format));

    let format = match run {
        Ok(format) => format,
        Err(e) => {
            handler.extractor.rollback();
            return Err(e);
        }
    };
    let output_path = match &o.target {
        ExtractTarget::Smart(dir) => unwrap_single_item(&root, dir),
        _ => root,
    };
    tracker.finish();
    Ok(OperationSummary {
        output_path,
        format,
        files_processed: tracker.files_done(),
        bytes_processed: tracker.bytes_done(),
        archive_size: None,
        skipped: handler.extractor.skipped(),
        elapsed_ms: tracker.elapsed().as_millis() as u64,
    })
}

/// Un dossier qui ne contient qu'un seul élément ne sert à rien : on sort l'élément.
/// Au moindre doute, le dossier reste en place.
fn unwrap_single_item(root: &Path, dir: &Path) -> PathBuf {
    let single = fs::read_dir(root).ok().and_then(|mut items| {
        let first = items.next()?.ok()?;
        items.next().is_none().then(|| first.file_name())
    });
    let Some(name) = single else { return root.to_path_buf() };
    // Passage par un nom provisoire : l'élément porte souvent le même nom que son dossier.
    let hidden = dir.join(format!(".rarar-{}", std::process::id()));
    let Ok(temp) = claim_unique(&hidden, |p| rename_new(root, p)) else { return root.to_path_buf() };
    match claim_unique(&dir.join(&name), |p| rename_new(&temp.join(&name), p)) {
        Ok(target) => {
            let _ = fs::remove_dir(&temp);
            target
        }
        Err(_) => claim_unique(root, |p| rename_new(&temp, p)).unwrap_or(temp),
    }
}

/// Crée une archive. Elle n'apparaît sous son nom qu'une fois complète, et ne remplace jamais
/// rien : si le nom est pris, elle est numérotée. Le résumé donne le nom retenu.
pub fn create_archive(
    o: &CreateOptions,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    boost_current_thread();
    cancel.check()?;
    let password = non_empty(o.password.as_deref());
    if !o.format.supports_create() {
        return Err(Error::Unsupported("RAR archives can only be extracted".into()));
    }
    if password.is_some() && !o.format.supports_encryption() {
        return Err(Error::InvalidInput(format!("{} cannot be encrypted", o.format.label())));
    }
    let inputs = collect_inputs(&o.inputs, o.exclude_junk)?;
    tracker.set_totals(inputs.file_count, inputs.total_bytes);

    let dir = o.output_path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(Error::file(dir))?;
    let name = o.output_path.file_name().unwrap_or_default().to_string_lossy();
    let mut file = None;
    let temp = claim_unique(&dir.join(format!(".{name}.part")), |p| {
        file = Some(File::create_new(p)?);
        Ok(())
    })
    .map_err(Error::file(&o.output_path))?;

    let run = || -> Result<(u64, PathBuf)> {
        let out = file.ok_or_else(|| Error::Other("no output file".into()))?;
        let out = match o.format {
            ArchiveFormat::Zip => {
                zip_writer::create(&inputs, out, o.level, password, o.threads, tracker, cancel)?
            }
            ArchiveFormat::SevenZ => {
                sevenz_fmt::create(&inputs, out, o.level, password, o.threads, tracker, cancel)?
            }
            _ => tar_fmt::create(o, &inputs, out, tracker, cancel)?,
        };
        cancel.check()?;
        let size = out.metadata().map_err(Error::Io)?.len();
        drop(out);
        let path = claim_unique(&o.output_path, |p| rename_new(&temp, p)).map_err(Error::file(&o.output_path))?;
        Ok((size, path))
    };
    let (size, output_path) = run().inspect_err(|_| drop(fs::remove_file(&temp)))?;
    tracker.finish();
    Ok(OperationSummary {
        output_path,
        format: o.format,
        files_processed: tracker.files_done(),
        bytes_processed: tracker.bytes_done(),
        archive_size: Some(size),
        skipped: inputs.skipped,
        elapsed_ms: tracker.elapsed().as_millis() as u64,
    })
}

struct TestHandler;
struct Discard;

impl Write for Discard {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Output for Discard {
    fn finish(self: Box<Self>) -> Result<()> {
        Ok(())
    }
}

impl Handler for TestHandler {
    fn wants(&self, _: &str) -> bool {
        true
    }
    fn item(&self, _: &str, _: Item<'_>, _: FileAttributes) -> Result<()> {
        Ok(())
    }
    fn open<'s>(
        &'s self,
        _: &str,
        _: Option<u64>,
        _: FileAttributes,
    ) -> Result<Option<Box<dyn Output + 's>>> {
        Ok(Some(Box::new(Discard)))
    }
}

/// Décode tout et vérifie les sommes de contrôle, sans rien écrire.
pub fn test_archive(
    path: &Path,
    password: Option<&str>,
    threads: usize,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let format = walk(&Walk {
        archive: path,
        password: non_empty(password),
        threads: thread_count(threads),
        handler: &TestHandler,
        tracker,
        cancel,
    })?;
    tracker.finish();
    Ok(OperationSummary {
        output_path: path.to_path_buf(),
        format,
        files_processed: tracker.files_done(),
        bytes_processed: tracker.bytes_done(),
        archive_size: None,
        skipped: 0,
        elapsed_ms: tracker.elapsed().as_millis() as u64,
    })
}

struct PreviewHandler<'a> {
    path: &'a str,
    limit: usize,
    found: Mutex<Option<(Vec<u8>, Option<u64>)>>,
}

struct Capture<'a, 'b> {
    handler: &'a PreviewHandler<'b>,
}

impl Write for Capture<'_, '_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut found = self.handler.found.lock().unwrap_or_else(|e| e.into_inner());
        let Some((data, _)) = found.as_mut() else { return Err(io::ErrorKind::BrokenPipe.into()) };
        let room = self.handler.limit.saturating_sub(data.len());
        data.extend_from_slice(&buf[..buf.len().min(room)]);
        if buf.len() >= room { Err(Marker::Enough.io()) } else { Ok(buf.len()) }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Output for Capture<'_, '_> {
    fn finish(self: Box<Self>) -> Result<()> {
        Ok(())
    }
}

impl Handler for PreviewHandler<'_> {
    fn wants(&self, path: &str) -> bool {
        path == self.path
    }
    fn item(&self, _: &str, _: Item<'_>, _: FileAttributes) -> Result<()> {
        Ok(())
    }
    fn open<'s>(
        &'s self,
        _: &str,
        size: Option<u64>,
        _: FileAttributes,
    ) -> Result<Option<Box<dyn Output + 's>>> {
        let mut found = self.found.lock().unwrap_or_else(|e| e.into_inner());
        if found.is_some() {
            return Ok(None);
        }
        *found = Some((Vec::new(), size));
        Ok(Some(Box::new(Capture { handler: self })))
    }

    fn satisfied(&self) -> bool {
        self.found.lock().is_ok_and(|f| f.is_some())
    }
}

/// Aperçu borné d'un fichier de l'archive, sans passer par le disque.
pub fn preview_entry(archive: &Path, entry: &str, password: Option<&str>) -> Result<PreviewContent> {
    let entry = crate::security::normalize(entry)?;
    // Un octet de plus que la limite, pour savoir si le contenu est tronqué.
    let limit = max_preview_bytes_for_entry(&entry) + 1;
    let handler = PreviewHandler { path: &entry, limit, found: Mutex::new(None) };
    let result = walk(&Walk {
        archive,
        password: non_empty(password),
        threads: 1,
        handler: &handler,
        tracker: &ProgressTracker::silent("preview"),
        cancel: &CancelToken::new(),
    });
    match result {
        Err(e) if !e.is_enough() => return Err(e),
        _ => {}
    }
    let found = handler.found.into_inner().unwrap_or_else(|e| e.into_inner());
    let (data, size) = found.ok_or_else(|| Error::EntryNotFound(entry.clone()))?;
    Ok(build_preview(&entry, &data, size.unwrap_or(data.len() as u64)))
}
