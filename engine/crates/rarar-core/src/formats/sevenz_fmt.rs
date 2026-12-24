//! 7z : lecture et écriture parallèles par blocs. Dérivé de RustyRAR (© Sujalx7, MIT),
//! porté de `sevenz-rust` (abandonné, un seul cœur) à `sevenz-rust2`.

use rayon::prelude::*;
use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{
    Archive, ArchiveEntry as SzEntry, ArchiveWriter, BlockDecoder, EncoderConfiguration,
    EncoderMethod, NtTime, Password, SourceReader, prepare_block,
};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::{InputItem, InputKind, Inputs, Item, Walk, build_listing, listable};
use crate::error::{Error, Marker, Result};
use crate::extractor::FileAttributes;
use crate::model::{ArchiveEntry, ArchiveFormat, ArchiveListing, CompressionLevel};
use crate::platform::{S_IFLNK, S_IFMT, SharedFile, physical_memory, thread_count, worker_pool};
use crate::progress::{CancelToken, ProgressTracker, TrackedReader};
use crate::security::normalize;

const UNIX_EXTENSION: u32 = 0x8000;

fn open(path: &Path, password: Option<&str>) -> Result<(Archive, SharedFile, Password)> {
    let password_key = password.map_or_else(Password::empty, Password::new);
    let mut file = SharedFile::open(path).map_err(Error::file(path))?;
    let archive = Archive::read(&mut file, &password_key).map_err(|e| match e {
        // En-tête chiffré : une clé fausse donne un contenu illisible, pas une erreur précise.
        sevenz_rust2::Error::PasswordRequired => Error::PasswordRequired,
        e if password.is_some() && !matches!(e, sevenz_rust2::Error::BadSignature(_)) => {
            match header_is_encrypted(path) {
                true => Error::InvalidPassword,
                false => sz_error(e, false),
            }
        }
        e => sz_error(e, false),
    })?;
    Ok((archive, file, password_key))
}

/// Sans mot de passe, un en-tête chiffré échoue précisément sur « mot de passe requis ».
fn header_is_encrypted(path: &Path) -> bool {
    File::open(path).is_ok_and(|mut f| {
        matches!(Archive::read(&mut f, &Password::empty()), Err(sevenz_rust2::Error::PasswordRequired))
    })
}

fn attributes(e: &SzEntry) -> FileAttributes {
    let unix = e.has_windows_attributes && e.windows_attributes & UNIX_EXTENSION != 0;
    FileAttributes {
        mode: unix.then_some(e.windows_attributes >> 16),
        modified: e.has_last_modified_date.then(|| {
            match SystemTime::from(e.last_modified_date).duration_since(UNIX_EPOCH) {
                Ok(d) => d.as_secs() as i64,
                Err(e) => -(e.duration().as_secs() as i64),
            }
        }),
    }
}

fn is_link(e: &SzEntry) -> bool {
    attributes(e).mode.is_some_and(|m| m & S_IFMT == S_IFLNK)
}

pub fn list(path: &Path, password: Option<&str>) -> Result<ArchiveListing> {
    let (archive, _, _) = open(path, password)?;
    let entries = archive.files.iter().enumerate().filter(|(_, f)| !f.is_anti_item).filter_map(|(i, f)| {
        Some(ArchiveEntry {
            path: listable(f.name())?,
            is_dir: f.is_directory(),
            is_link: is_link(f),
            size: Some(f.size),
            compressed_size: None,
            modified: attributes(f).modified,
            encrypted: f.has_stream && archive.is_file_encrypted(i),
            method: None,
            crc32: f.has_crc.then_some(f.crc as u32),
        })
    });
    build_listing(path, ArchiveFormat::SevenZ, archive.is_solid, entries.collect())
}

pub fn walk(w: &Walk<'_>) -> Result<()> {
    let (archive, file, password) = open(w.archive, w.password)?;
    let wanted = |e: &SzEntry| -> Result<Option<String>> {
        let path = normalize(e.name())?;
        Ok((!path.is_empty() && !e.is_anti_item && w.handler.wants(&path)).then_some(path))
    };

    // Dossiers et fichiers vides n'appartiennent à aucun bloc.
    let (mut files, mut bytes) = (0, 0);
    let mut encrypted = false;
    let mut blocks = vec![0usize; archive.blocks.len()];
    for (i, e) in archive.files.iter().enumerate() {
        let Some(path) = wanted(e)? else { continue };
        if e.is_directory() {
            w.handler.item(&path, Item::Dir, attributes(e))?;
            continue;
        }
        files += 1;
        if !e.has_stream {
            w.copy_entry(&path, Some(0), attributes(e), &mut io::empty())?;
            continue;
        }
        bytes += e.size;
        encrypted |= archive.is_file_encrypted(i);
        if let Some(Some(b)) = archive.stream_map.file_block_index.get(i) {
            blocks[*b] += 1;
        }
    }
    if encrypted && w.password.is_none() {
        return Err(Error::PasswordRequired);
    }
    w.tracker.set_totals(files, bytes);

    let jobs: Vec<(usize, usize)> =
        blocks.into_iter().enumerate().filter(|&(_, wanted)| wanted > 0).collect();
    let threads = thread_count(w.threads);
    let per_block = (threads / jobs.len().max(1)).max(1) as u32;
    let result = worker_pool(threads)?.install(|| {
        jobs.par_iter().with_max_len(1).try_for_each(|&(block, mut remaining)| {
            let mut file = file.clone();
            let decoder = BlockDecoder::new(per_block, block, &archive, &password, &mut file);
            // La bibliothèque n'accepte que son propre type d'erreur : on garde la nôtre à part.
            let mut failure = None;
            let outcome = decoder.for_each_entries(&mut |e, reader| {
                let step = (|| -> Result<bool> {
                    w.cancel.check()?;
                    let path = match wanted(e)? {
                        Some(path) if e.has_stream => path,
                        _ => {
                            drain(w, reader)?;
                            return Ok(true);
                        }
                    };
                    if is_link(e) {
                        w.read_link(&path, attributes(e), reader)?;
                        w.tracker.inc_files(1);
                    } else {
                        w.copy_entry(&path, Some(e.size), attributes(e), reader)?;
                    }
                    remaining -= 1;
                    // Inutile de décoder la fin du bloc si plus rien n'y est demandé.
                    Ok(remaining > 0)
                })();
                step.map_err(|e| {
                    failure = Some(e);
                    io::Error::other("stopped").into()
                })
            });
            match (failure, outcome) {
                (Some(Error::Corrupt(_)), _) if encrypted => Err(Error::InvalidPassword),
                (Some(e), _) => Err(e),
                (None, Err(e)) => Err(sz_error(e, encrypted)),
                (None, Ok(_)) => Ok(()),
            }
        })
    });
    w.cancel.check().and(result)
}

/// Décode sans garder, pour atteindre la suite d'un bloc solide, en restant annulable.
fn drain(w: &Walk<'_>, reader: &mut dyn Read) -> Result<()> {
    let mut buf = vec![0u8; 128 * 1024];
    while reader.read(&mut buf).map_err(Error::decode)? > 0 {
        w.cancel.check()?;
    }
    Ok(())
}

fn sz_error(e: sevenz_rust2::Error, encrypted: bool) -> Error {
    use sevenz_rust2::Error as E;
    match e {
        E::PasswordRequired => Error::PasswordRequired,
        E::MaybeBadPassword(_) => Error::InvalidPassword,
        E::ChecksumVerificationFailed if encrypted => Error::InvalidPassword,
        E::Io(e, _) | E::FileOpen(e, _) => Error::decode(e),
        E::UnsupportedCompressionMethod(m) => Error::Unsupported(m),
        E::Unsupported(m) => Error::Unsupported(m.into_owned()),
        E::ExternalUnsupported => Error::Unsupported("external 7z header".into()),
        e => Error::Corrupt(e.to_string()),
    }
}

struct Settings {
    preset: u32,
    dictionary: u32,
    /// Taille d'un bloc indépendant : l'unité de travail d'un cœur, à la compression comme
    /// à l'extraction. Plus il est grand, meilleur est le taux.
    block: u64,
}

fn settings(level: CompressionLevel) -> Settings {
    match level {
        CompressionLevel::Store => Settings { preset: 0, dictionary: 0, block: 64 << 20 },
        CompressionLevel::Fast => Settings { preset: 1, dictionary: 1 << 20, block: 16 << 20 },
        CompressionLevel::Normal => Settings { preset: 6, dictionary: 8 << 20, block: 32 << 20 },
        CompressionLevel::Maximum => Settings { preset: 9, dictionary: 32 << 20, block: 64 << 20 },
    }
}

pub fn create<W: Write + Seek>(
    inputs: &Inputs,
    out: W,
    level: CompressionLevel,
    password: Option<&str>,
    threads: usize,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<W> {
    let s = settings(level);
    // Un encodeur LZMA2 occupe environ 12 fois son dictionnaire. On se limite au quart de la
    // mémoire pour que le Mac reste fluide.
    let per_thread = u64::from(s.dictionary) * 12 + s.block;
    let threads = thread_count(threads).min((physical_memory() / 4 / per_thread).max(1) as usize);
    let pool = worker_pool(threads)?;

    let aes = password.map(|p| AesEncoderOptions::new(Password::new(p)));
    let methods = |threads: usize| -> Vec<EncoderConfiguration> {
        let codec = if level == CompressionLevel::Store {
            EncoderConfiguration::new(EncoderMethod::COPY)
        } else {
            let mut o = match threads {
                1 => Lzma2Options::from_level(s.preset),
                n => Lzma2Options::from_level_mt(s.preset, n as u32, s.block),
            };
            o.set_dictionary_size(s.dictionary);
            o.set_cancellation(cancel.flag());
            // L'encodeur lit des centaines de Mo d'avance : c'est ce qu'il a compressé qui compte.
            o.set_progress(tracker.bytes_counter());
            o.into()
        };
        aes.clone().map(Into::into).into_iter().chain([codec]).collect()
    };
    let single = Arc::new(methods(1));

    // `sevenz-rust2` écrit les données chiffrées par paquets de 16 octets : sans tampon, chacun
    // coûterait un appel système.
    let out = BufWriter::with_capacity(1 << 20, out);
    let mut writer = ArchiveWriter::new(out).map_err(write_error)?;
    writer.set_content_methods(methods(threads));

    let (mut small, mut large, mut bare) = (Vec::new(), Vec::new(), Vec::new());
    for item in &inputs.items {
        match item.kind {
            InputKind::File if item.size >= s.block => large.push(item),
            InputKind::File if item.size > 0 => small.push(item),
            InputKind::Symlink(_) => small.push(item),
            _ => bare.push(item),
        }
    }
    for item in bare {
        writer.push_archive_entry::<io::Empty>(entry_for(item), None).map_err(write_error)?;
        tracker.inc_files(u64::from(item.kind == InputKind::File));
    }

    // Regrouper les fichiers de même type améliore nettement le taux de compression.
    small.sort_by_key(|i| i.disk_path.extension().map(|e| e.to_ascii_lowercase()));
    let mut batches: Vec<Vec<&InputItem>> = Vec::new();
    let mut filled = s.block;
    for item in small {
        if filled + item.size > s.block {
            batches.push(Vec::new());
            filled = 0;
        }
        filled += item.size;
        batches.last_mut().expect("lot créé juste avant").push(item);
    }

    pool.in_place_scope(|scope| -> Result<()> {
        let mut queue = VecDeque::new();
        let mut batches = batches.into_iter();
        loop {
            while queue.len() <= threads {
                let Some(batch) = batches.next() else { break };
                let (tx, rx) = sync_channel(1);
                let methods = single.clone();
                scope.spawn(move |_| {
                    let entries = batch.iter().map(|i| entry_for(i)).collect();
                    let sources = batch.iter().map(|i| Source::new(i, level, tracker, cancel).into()).collect();
                    let _ = tx.send(prepare_block(methods, entries, sources).map_err(write_error));
                });
                queue.push_back(rx);
            }
            let Some(rx) = queue.pop_front() else { return Ok(()) };
            let block = rx.recv().map_err(|_| Error::Other("worker stopped".into()))?;
            // Une annulation passe avant l'erreur qu'elle provoque dans les encodeurs.
            cancel.check()?;
            writer.push_prepared_block(block?).map_err(write_error)?;
        }
    })?;

    for item in large {
        cancel.check()?;
        let source: SourceReader<_> = Source::new(item, level, tracker, cancel).into();
        let pushed = writer.push_archive_entries(vec![entry_for(item)], vec![source]).map(drop);
        cancel.check()?;
        pushed.map_err(write_error)?;
    }
    writer.finish()?.into_inner().map_err(|e| e.into_error().into())
}

fn write_error(e: sevenz_rust2::Error) -> Error {
    match e {
        sevenz_rust2::Error::Io(e, _) | sevenz_rust2::Error::FileOpen(e, _) => Error::from(e),
        e => Error::Other(e.to_string()),
    }
}

fn entry_for(item: &InputItem) -> SzEntry {
    let mut e = match item.kind {
        InputKind::Dir => SzEntry::new_directory(&item.archive_path),
        _ => SzEntry::new_file(&item.archive_path),
    };
    let time = u64::try_from(item.modified).ok().map(|s| UNIX_EPOCH + Duration::from_secs(s));
    if let Some(t) = time.and_then(|t| NtTime::try_from(t).ok()) {
        e.last_modified_date = t;
        e.has_last_modified_date = true;
    }
    let dos = if item.kind == InputKind::Dir { 0x10 } else { 0x20 };
    e.has_windows_attributes = true;
    e.windows_attributes = dos | UNIX_EXTENSION | (item.mode & 0xFFFF) << 16;
    e
}

/// Source ouverte seulement quand son tour vient : un bloc peut contenir des milliers de fichiers.
struct Source<'a> {
    item: &'a InputItem,
    level: CompressionLevel,
    tracker: &'a ProgressTracker,
    cancel: &'a CancelToken,
    state: SourceState<'a>,
}

enum SourceState<'a> {
    Closed,
    File(TrackedReader<'a, io::Take<File>>),
    Link(io::Cursor<Vec<u8>>),
    Done,
}

impl<'a> Source<'a> {
    fn new(
        item: &'a InputItem,
        level: CompressionLevel,
        tracker: &'a ProgressTracker,
        cancel: &'a CancelToken,
    ) -> Self {
        Self { item, level, tracker, cancel, state: SourceState::Closed }
    }
}

impl Read for Source<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let SourceState::Closed = self.state {
            self.tracker.set_current_file(&self.item.archive_path);
            self.state = match &self.item.kind {
                InputKind::Symlink(t) => SourceState::Link(io::Cursor::new(t.clone().into_bytes())),
                _ => {
                    let path = &self.item.disk_path;
                    let file = File::open(path)
                        .map_err(|e| Marker::Sink(Box::new(Error::file(path)(e))).io())?;
                    // Sans compression, aucun encodeur ne compte : on suit la lecture.
                    let tracked = match self.level {
                        CompressionLevel::Store => TrackedReader::source,
                        _ => TrackedReader::uncounted,
                    };
                    SourceState::File(tracked(file.take(self.item.size), self.tracker, self.cancel))
                }
            };
        }
        let n = match &mut self.state {
            SourceState::File(r) => r.read(buf)?,
            SourceState::Link(r) => r.read(buf)?,
            SourceState::Closed | SourceState::Done => return Ok(0),
        };
        if n == 0 {
            self.state = SourceState::Done;
            self.tracker.inc_files(1);
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// L'encodeur 7z lit d'avance un bloc par cœur : compter la lecture affichait 100 % presque aussitôt.
    /// L'archive reste en mémoire : sur un disque occupé, l'écrire peut durer plus que la compression mesurée ici.
    #[test]
    fn progress_follows_compression_not_reading() {
        const SIZE: usize = 96 << 20;
        let t = tempfile::TempDir::new().unwrap();
        let src = t.path().join("s.bin");
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let noise = std::iter::repeat_with(|| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x.to_le_bytes()
        });
        std::fs::write(&src, noise.take(SIZE / 8).flatten().collect::<Vec<u8>>()).unwrap();
        let inputs = crate::formats::collect_inputs(&[src], false).unwrap();
        let tracker = ProgressTracker::silent("create");
        tracker.set_totals(inputs.file_count, inputs.total_bytes);
        let start = Instant::now();
        let mut full = None;
        std::thread::scope(|s| {
            let h = s.spawn(|| {
                let out = io::Cursor::new(Vec::new());
                create(&inputs, out, CompressionLevel::Normal, None, 4, &tracker, &CancelToken::new())
            });
            while !h.is_finished() {
                if full.is_none() && tracker.snapshot().percent >= Some(99.0) {
                    full = Some(start.elapsed());
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(h.join().unwrap().unwrap().into_inner().len() > SIZE);
        });
        let total = start.elapsed();
        assert_eq!(tracker.bytes_done(), SIZE as u64);
        println!("99 % après {full:?} sur {total:?}");
        assert!(full.is_none_or(|f| f > total / 2), "99 % affichés après {full:?} sur {total:?}");
    }
}
