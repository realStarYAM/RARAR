//! TAR, GZ, ZST et leurs combinaisons. Dérivé de RustyRAR (© Sujalx7, MIT).

use flate2::{Compression, read::MultiGzDecoder, write::GzEncoder};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use tar::{Archive, Builder, EntryType, Header};

use super::{InputItem, InputKind, Inputs, Item, Walk, build_listing, listable};
use crate::error::{Error, Result};
use crate::extractor::FileAttributes;
use crate::model::{ArchiveEntry, ArchiveFormat, ArchiveListing, CreateOptions};
use crate::platform::{S_IFLNK, thread_count};
use crate::progress::{CancelToken, ProgressTracker, TrackedReader};
use crate::security::normalize;

fn decoder<'a, R: Read + 'a>(raw: R, format: ArchiveFormat) -> Result<Box<dyn Read + 'a>> {
    let raw = BufReader::with_capacity(256 * 1024, raw);
    Ok(match format {
        ArchiveFormat::Tar => Box::new(raw),
        ArchiveFormat::TarGz | ArchiveFormat::Gz => Box::new(MultiGzDecoder::new(raw)),
        ArchiveFormat::TarZst | ArchiveFormat::Zst => {
            let mut d = zstd::stream::read::Decoder::with_buffer(raw).map_err(Error::Io)?;
            // Accepte les archives faites avec `zstd --long`, jusqu'à 2 Gio de fenêtre.
            d.window_log_max(31).map_err(Error::Io)?;
            Box::new(d)
        }
        _ => return Err(Error::Unsupported(format.label().into())),
    })
}

pub fn list(path: &Path, format: ArchiveFormat) -> Result<ArchiveListing> {
    let file = File::open(path).map_err(Error::file(path))?;
    let size = file.metadata().map_err(Error::Io)?.len();
    if matches!(format, ArchiveFormat::Gz | ArchiveFormat::Zst) {
        let entry = ArchiveEntry {
            path: single_name(path),
            is_dir: false,
            is_link: false,
            size: single_size(file, size, format),
            compressed_size: Some(size),
            modified: None,
            encrypted: false,
            method: Some(if format == ArchiveFormat::Gz { "GZip" } else { "Zstandard" }.into()),
            crc32: None,
        };
        return build_listing(path, format, false, vec![entry]);
    }

    let mut archive = Archive::new(decoder(file, format)?);
    let mut entries = Vec::new();
    for entry in archive.entries().map_err(Error::decode)? {
        let mut entry = entry.map_err(Error::decode)?;
        let kind = entry.header().entry_type();
        if is_metadata(kind) || is_apple_double(&mut entry)?.0 {
            continue;
        }
        let raw = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let Some(path) = listable(&raw) else { continue };
        entries.push(ArchiveEntry {
            path,
            is_dir: kind.is_dir(),
            is_link: kind.is_symlink() || kind.is_hard_link(),
            size: Some(entry.size()),
            compressed_size: None,
            modified: entry.header().mtime().ok().map(|t| t as i64),
            encrypted: false,
            method: None,
            crc32: None,
        });
    }
    // Un TAR compressé se lit forcément depuis le début.
    build_listing(path, format, format != ArchiveFormat::Tar, entries)
}

pub fn walk(w: &Walk<'_>, format: ArchiveFormat) -> Result<()> {
    let file = File::open(w.archive).map_err(Error::file(w.archive))?;
    w.tracker.set_input_total(file.metadata().map_err(Error::Io)?.len());
    let mut stream = decoder(TrackedReader::input(file, w.tracker, w.cancel), format)?;

    if matches!(format, ArchiveFormat::Gz | ArchiveFormat::Zst) {
        let name = single_name(w.archive);
        if w.handler.wants(&name) {
            w.tracker.set_totals(1, 0);
            w.copy_entry(&name, None, FileAttributes::default(), &mut stream)?;
        }
        return Ok(());
    }

    let mut archive = Archive::new(stream);
    for entry in archive.entries().map_err(Error::decode)? {
        w.cancel.check()?;
        let mut entry = entry.map_err(Error::decode)?;
        let kind = entry.header().entry_type();
        if is_metadata(kind) {
            continue;
        }
        let (skip, head) = is_apple_double(&mut entry)?;
        if skip {
            continue;
        }
        let path = normalize(&String::from_utf8_lossy(&entry.path_bytes()))?;
        if path.is_empty() || !w.handler.wants(&path) {
            continue;
        }
        let attributes = FileAttributes {
            mode: entry.header().mode().ok(),
            modified: entry.header().mtime().ok().map(|t| t as i64),
        };
        let link = entry.link_name_bytes().map(|l| String::from_utf8_lossy(&l).into_owned());
        match kind {
            EntryType::Directory => w.handler.item(&path, Item::Dir, attributes)?,
            EntryType::Symlink => {
                w.handler.item(&path, Item::Symlink(&link.unwrap_or_default()), attributes)?;
            }
            EntryType::Link => {
                let source = normalize(&link.unwrap_or_default())?;
                w.handler.item(&path, Item::Hardlink(&source), attributes)?;
            }
            EntryType::Regular | EntryType::Continuous | EntryType::GNUSparse => {
                let size = entry.size();
                w.copy_entry(&path, Some(size), attributes, &mut head.as_slice().chain(&mut entry))?;
            }
            _ => w.handler.item(&path, Item::Special, attributes)?,
        }
        if w.handler.satisfied() {
            return Ok(());
        }
    }
    // La somme de contrôle d'un GZ ou d'un ZST est tout à la fin, après la marque de fin du TAR.
    // Sans cette dernière lecture, des données abîmées passeraient pour bonnes.
    io::copy(&mut archive.into_inner(), &mut io::sink()).map_err(Error::decode)?;
    Ok(())
}

fn is_metadata(kind: EntryType) -> bool {
    kind.is_pax_global_extensions()
        || kind.is_pax_local_extensions()
        || kind.is_gnu_longname()
        || kind.is_gnu_longlink()
}

/// Le `tar` du Mac double certains fichiers d'un `._nom` contenant leurs attributs étendus.
/// Rend aussi les octets lus pour s'en assurer, car un vrai fichier peut porter un tel nom.
fn is_apple_double<R: Read>(entry: &mut tar::Entry<'_, R>) -> Result<(bool, Vec<u8>)> {
    let mut head = Vec::new();
    let path = entry.path_bytes();
    let name = path.rsplit(|b| *b == b'/').next().unwrap_or_default();
    if name.starts_with(b"._") && entry.header().entry_type().is_file() {
        entry.take(4).read_to_end(&mut head).map_err(Error::decode)?;
    }
    Ok((head == [0x00, 0x05, 0x16, 0x07], head))
}

pub fn create<W: Write>(
    o: &CreateOptions,
    inputs: &Inputs,
    out: W,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<W> {
    let single = matches!(o.format, ArchiveFormat::Gz | ArchiveFormat::Zst);
    if single && !matches!(inputs.items.as_slice(), [i] if i.kind == InputKind::File) {
        return Err(Error::InvalidInput(".gz and .zst hold exactly one file".into()));
    }
    let write = |out: &mut dyn Write| -> Result<()> {
        if !single {
            return write_tar(out, &inputs.items, tracker, cancel);
        }
        let item = &inputs.items[0];
        tracker.set_current_file(&item.archive_path);
        let inner = File::open(&item.disk_path).map_err(Error::file(&item.disk_path))?;
        let exact = Exact { inner, left: item.size };
        io::copy(&mut TrackedReader::source(exact, tracker, cancel), out)?;
        tracker.inc_files(1);
        Ok(())
    };
    match o.format {
        ArchiveFormat::Tar => {
            let mut out = BufWriter::with_capacity(1 << 20, out);
            write(&mut out)?;
            out.into_inner().map_err(|e| e.into_error().into())
        }
        ArchiveFormat::TarGz | ArchiveFormat::Gz => {
            let out = BufWriter::with_capacity(1 << 20, out);
            let mut enc = GzEncoder::new(out, Compression::new(o.level.deflate_level()));
            write(&mut enc)?;
            enc.finish()?.into_inner().map_err(|e| e.into_error().into())
        }
        ArchiveFormat::TarZst | ArchiveFormat::Zst => {
            let mut enc = zstd::stream::write::Encoder::new(out, o.level.zstd_level())?;
            enc.multithread(thread_count(o.threads) as u32)?;
            enc.include_checksum(true)?;
            if single {
                // Permet d'afficher la taille réelle sans tout décompresser.
                enc.set_pledged_src_size(Some(inputs.items[0].size))?;
            }
            write(&mut enc)?;
            Ok(enc.finish()?)
        }
        _ => Err(Error::Unsupported(o.format.label().into())),
    }
}

fn write_tar(
    out: &mut dyn Write,
    items: &[InputItem],
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<()> {
    let mut builder = Builder::new(out);
    for item in items {
        cancel.check()?;
        tracker.set_current_file(&item.archive_path);
        name_encoding(&mut builder, item)?;
        let mut header = Header::new_gnu();
        header.set_mode(item.mode & 0o7777);
        header.set_mtime(item.modified.max(0) as u64);
        header.set_size(0);
        match &item.kind {
            InputKind::Dir => {
                header.set_entry_type(EntryType::Directory);
                builder.append_data(&mut header, format!("{}/", item.archive_path), io::empty())?;
            }
            InputKind::Symlink(target) => {
                header.set_entry_type(EntryType::Symlink);
                header.set_mode((S_IFLNK | 0o777) & 0o777);
                builder.append_link(&mut header, &item.archive_path, target)?;
                tracker.inc_files(1);
            }
            InputKind::File => {
                header.set_entry_type(EntryType::Regular);
                header.set_size(item.size);
                let file = File::open(&item.disk_path).map_err(Error::file(&item.disk_path))?;
                // Un fichier qui change de taille en cours de route décalerait toute l'archive.
                let mut exact = Exact { inner: file, left: item.size };
                let reader = TrackedReader::source(&mut exact, tracker, cancel);
                builder.append_data(&mut header, &item.archive_path, reader)?;
                tracker.inc_files(1);
            }
        }
    }
    builder.finish()?;
    Ok(())
}

/// Le format TAR ne dit pas comment ses noms sont encodés, et `tar.exe` de Windows les lit alors
/// dans une vieille page de code. L'en-tête PAX, lui, est toujours en UTF-8.
fn name_encoding(builder: &mut Builder<&mut dyn Write>, item: &InputItem) -> Result<()> {
    let slash = if item.kind == InputKind::Dir { "/" } else { "" };
    let path = format!("{}{slash}", item.archive_path);
    let mut fields = Vec::new();
    if !path.is_ascii() {
        fields.push(("path", path.as_bytes()));
    }
    if let InputKind::Symlink(target) = &item.kind
        && !target.is_ascii()
    {
        fields.push(("linkpath", target.as_bytes()));
    }
    if !fields.is_empty() {
        builder.append_pax_extensions(fields)?;
    }
    Ok(())
}

/// Fournit exactement `left` octets : coupe ce qui dépasse, complète par des zéros.
struct Exact<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Exact<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let max = buf.len().min(self.left.try_into().unwrap_or(usize::MAX));
        let mut n = self.inner.read(&mut buf[..max])?;
        if n == 0 && max > 0 {
            buf[..max].fill(0);
            n = max;
        }
        self.left -= n as u64;
        Ok(n)
    }
}

/// Nom du fichier contenu dans un `.gz` ou un `.zst` simple.
fn single_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let lower = name.to_ascii_lowercase();
    [".gz", ".zst", ".zstd"]
        .iter()
        .find(|s| lower.ends_with(**s) && name.len() > s.len())
        .map(|s| name[..name.len() - s.len()].to_owned())
        .unwrap_or_else(|| format!("{name}.out"))
}

/// Taille décompressée annoncée par le fichier, quand elle est fiable.
fn single_size(mut file: File, len: u64, format: ArchiveFormat) -> Option<u64> {
    if format == ArchiveFormat::Zst {
        let mut head = Vec::new();
        file.take(18).read_to_end(&mut head).ok()?;
        return zstd::zstd_safe::get_frame_content_size(&head).ok().flatten();
    }
    // Les 4 derniers octets d'un GZ donnent la taille modulo 4 Gio. On ne s'y fie que si le
    // résultat est plausible : DEFLATE ne dépasse jamais un facteur 1032.
    let mut tail = [0u8; 4];
    file.seek(SeekFrom::End(-4)).ok()?;
    file.read_exact(&mut tail).ok()?;
    let size = u64::from(u32::from_le_bytes(tail));
    (len < 4_000_000 && size <= len * 1032 && size + 64 >= len.saturating_sub(64)).then_some(size)
}
