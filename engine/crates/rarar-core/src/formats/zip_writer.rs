//! Écriture des ZIP sur tous les cœurs.
//!
//! RustyRAR ne parallélisait que la lecture des fichiers ; la compression restait sur un seul
//! cœur. Ici, chaque fichier est découpé en blocs d'un Mio compressés séparément (méthode de
//! `pigz`) : un seul gros fichier profite donc lui aussi de tous les cœurs. Chaque bloc reprend
//! les 32 derniers Kio du précédent comme dictionnaire, pour garder le même taux de compression.
//!
//! Le chiffrement suit la norme WinZip AES-256 (AE-2), lue par 7-Zip, WinZip et WinRAR.

use aes::Aes256;
use aes::cipher::{Block as AesBlock, BlockCipherEncrypt, KeyInit};
use chrono::{DateTime, Datelike, Local, Timelike};
use crc32fast::Hasher;
use flate2::{Compress, Compression, FlushCompress, Status};
use hmac::{Hmac, Mac};
use rayon::Scope;
use sha1::Sha1;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::sync::mpsc::{Receiver, sync_channel};

use super::{InputItem, InputKind, Inputs};
use crate::error::{Error, Result};
use crate::model::CompressionLevel;
use crate::platform::{thread_count, worker_pool};
use crate::progress::{CancelToken, ProgressTracker};

const BLOCK: usize = 1 << 20;
const WINDOW: usize = 32 * 1024;
const MAX32: u64 = 0xFFFF_FFFF;
/// Au-delà, on réserve d'avance la place des tailles sur 64 bits (marge pour les données
/// incompressibles, qui grossissent très légèrement).
const ZIP64_FROM: u64 = MAX32 - (64 << 20);

const STORED: u16 = 0;
const DEFLATED: u16 = 8;
const AES: u16 = 99;

/// Résultat du travail d'un thread sur un bloc.
struct Block {
    data: Vec<u8>,
    crc: Hasher,
    raw_len: u64,
}

enum Pending<'a> {
    Begin(Box<Entry<'a>>, Option<Receiver<Result<Encryptor>>>),
    Block(Receiver<Result<Block>>, bool),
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
    let threads = thread_count(threads);
    let pool = worker_pool(threads)?;
    let mut zip = Zip { out: BufWriter::with_capacity(1 << 20, out), pos: 0, entries: Vec::new() };

    pool.in_place_scope(|scope| -> Result<()> {
        // File ordonnée du travail en cours. Sa longueur borne la mémoire utilisée.
        let mut queue: VecDeque<Pending<'_>> = VecDeque::new();
        let max_queue = threads * 2 + 2;

        for item in &inputs.items {
            cancel.check()?;
            let size = match &item.kind {
                InputKind::Dir => 0,
                InputKind::Symlink(target) => target.len() as u64,
                InputKind::File => item.size,
            };
            let compress = item.kind == InputKind::File && size > 0 && level != CompressionLevel::Store;
            let level = if compress { level } else { CompressionLevel::Store };
            let password = password.filter(|_| size > 0).map(str::to_owned);
            let entry = Entry::new(item, if compress { DEFLATED } else { STORED }, size, password.is_some())?;
            // Dériver une clé coûte un millier de hachages : chaque fichier le fait en parallèle.
            let key = password.map(|p| submit(scope, cancel, move || Encryptor::new(&p)));
            queue.push_back(Pending::Begin(Box::new(entry), key));

            match &item.kind {
                InputKind::Dir => {}
                InputKind::Symlink(target) => {
                    let data = target.clone().into_bytes();
                    let rx = submit(scope, cancel, move || encode(data, &[], level, true));
                    queue.push_back(Pending::Block(rx, true));
                }
                InputKind::File if size <= BLOCK as u64 => {
                    // Un petit fichier est lu par le thread qui le compresse.
                    let path = item.disk_path.clone();
                    let rx = submit(scope, cancel, move || {
                        let mut data = Vec::with_capacity(size as usize);
                        File::open(&path)
                            .and_then(|f| f.take(size).read_to_end(&mut data))
                            .map_err(Error::file(&path))?;
                        encode(data, &[], level, true)
                    });
                    queue.push_back(Pending::Block(rx, true));
                }
                InputKind::File => {
                    let path = &item.disk_path;
                    let mut file = File::open(path).map_err(Error::file(path))?.take(size);
                    let mut dictionary = Vec::new();
                    let mut current = read_block(&mut file).map_err(Error::file(path))?;
                    loop {
                        cancel.check()?;
                        let next = read_block(&mut file).map_err(Error::file(path))?;
                        let last = next.is_empty();
                        let tail = current[current.len().saturating_sub(WINDOW)..].to_vec();
                        let dict = std::mem::replace(&mut dictionary, tail);
                        let data = std::mem::replace(&mut current, next);
                        let rx = submit(scope, cancel, move || encode(data, &dict, level, last));
                        queue.push_back(Pending::Block(rx, last));
                        while queue.len() > max_queue {
                            zip.write_next(&mut queue, tracker, cancel)?;
                        }
                        if last {
                            break;
                        }
                    }
                }
            }
            while queue.len() > max_queue {
                zip.write_next(&mut queue, tracker, cancel)?;
            }
        }
        while !queue.is_empty() {
            zip.write_next(&mut queue, tracker, cancel)?;
        }
        Ok(())
    })?;
    zip.finish()
}

fn submit<T: Send + 'static>(
    scope: &Scope<'_>,
    cancel: &CancelToken,
    job: impl FnOnce() -> Result<T> + Send + 'static,
) -> Receiver<Result<T>> {
    let (tx, rx) = sync_channel(1);
    let cancel = cancel.clone();
    scope.spawn(move |_| {
        let _ = tx.send(if cancel.is_cancelled() { Err(Error::Cancelled) } else { job() });
    });
    rx
}

fn receive<T>(rx: &Receiver<Result<T>>) -> Result<T> {
    rx.recv().map_err(|_| Error::Other("worker stopped".into()))?
}

fn read_block(file: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(BLOCK);
    file.take(BLOCK as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

fn encode(data: Vec<u8>, dictionary: &[u8], level: CompressionLevel, last: bool) -> Result<Block> {
    let mut crc = Hasher::new();
    crc.update(&data);
    let raw_len = data.len() as u64;
    if level == CompressionLevel::Store {
        return Ok(Block { data, crc, raw_len });
    }
    let failed = |e: String| Error::Other(format!("deflate: {e}"));
    let mut z = Compress::new(Compression::new(level.deflate_level()), false);
    if !dictionary.is_empty() {
        z.set_dictionary(dictionary).map_err(|e| failed(e.to_string()))?;
    }
    // `Sync` termine un bloc intermédiaire sur un octet entier, sans clore le flux.
    let flush = if last { FlushCompress::Finish } else { FlushCompress::Sync };
    let mut out = Vec::with_capacity(data.len() / 2 + 4096);
    loop {
        let consumed = z.total_in() as usize;
        let status = z
            .compress_vec(&data[consumed..], &mut out, flush)
            .map_err(|e| failed(e.to_string()))?;
        let done = match status {
            Status::StreamEnd => true,
            // Le vidage est complet quand il reste de la place dans le tampon de sortie.
            _ => !last && z.total_in() as usize == data.len() && out.len() < out.capacity(),
        };
        if done {
            return Ok(Block { data: out, crc, raw_len });
        }
        out.reserve(out.capacity().max(64 * 1024));
    }
}

struct Entry<'a> {
    item: &'a InputItem,
    name: String,
    method: u16,
    encrypted: bool,
    zip64: bool,
    offset: u64,
    crc: Hasher,
    raw_size: u64,
    packed_size: u64,
    encryptor: Option<Encryptor>,
}

impl<'a> Entry<'a> {
    fn new(item: &'a InputItem, method: u16, size: u64, encrypted: bool) -> Result<Self> {
        let slash = if item.kind == InputKind::Dir { "/" } else { "" };
        let name = format!("{}{slash}", item.archive_path);
        if name.len() > u16::MAX as usize {
            return Err(Error::InvalidInput(format!("name too long: {name}")));
        }
        Ok(Self {
            item,
            name,
            method,
            encrypted,
            zip64: size >= ZIP64_FROM,
            offset: 0,
            crc: Hasher::new(),
            raw_size: 0,
            packed_size: 0,
            encryptor: None,
        })
    }

    /// Champs communs aux deux en-têtes : version, drapeaux, méthode, date, somme, tailles.
    fn common(&self, sizes64: bool) -> Vec<u8> {
        let version: u16 = if self.encrypted { 51 } else if sizes64 { 45 } else { 20 };
        // Bit 0 : chiffré. Bit 11 : nom en UTF-8.
        let flags: u16 = u16::from(self.encrypted) | 1 << 11;
        let (time, date) = dos_time(self.item.modified);
        // AE-2 remplace la somme de contrôle, qui trahirait le contenu, par une signature HMAC.
        let crc = if self.encrypted { 0 } else { self.crc.clone().finalize() };
        let size = |n: u64| if sizes64 { u32::MAX } else { n as u32 };
        let mut h = Vec::with_capacity(64);
        for v in [version, flags, if self.encrypted { AES } else { self.method }, time, date] {
            h.extend(v.to_le_bytes());
        }
        for v in [crc, size(self.packed_size), size(self.raw_size)] {
            h.extend(v.to_le_bytes());
        }
        h.extend((self.name.len() as u16).to_le_bytes());
        h
    }

    fn extra(&self, zip64: &[u64]) -> Vec<u8> {
        let mut x = Vec::new();
        if !zip64.is_empty() {
            x.extend(1u16.to_le_bytes());
            x.extend((zip64.len() as u16 * 8).to_le_bytes());
            zip64.iter().for_each(|v| x.extend(v.to_le_bytes()));
        }
        if let Ok(t) = i32::try_from(self.item.modified) {
            x.extend([b'U', b'T', 5, 0, 1]);
            x.extend(t.to_le_bytes());
            // L'Utilitaire d'archive du Mac ne lit que cet ancien champ (accès, modification).
            // Sans lui, il se rabat sur l'heure locale et se trompe d'une heure en été.
            x.extend([b'U', b'X', 8, 0]);
            x.extend([t.to_le_bytes(), t.to_le_bytes()].concat());
        }
        if self.encrypted {
            x.extend([0x01, 0x99, 7, 0, 2, 0, b'A', b'E', 3]);
            x.extend(self.method.to_le_bytes());
        }
        x
    }

    fn local_header(&self) -> Vec<u8> {
        let extra = match self.zip64 {
            true => self.extra(&[self.raw_size, self.packed_size]),
            false => self.extra(&[]),
        };
        let mut h = 0x0403_4b50u32.to_le_bytes().to_vec();
        h.extend(self.common(self.zip64));
        h.extend((extra.len() as u16).to_le_bytes());
        h.extend(self.name.as_bytes());
        h.extend(extra);
        h
    }

    fn central_header(&self) -> Vec<u8> {
        let mut wide = Vec::new();
        if self.zip64 {
            wide.extend([self.raw_size, self.packed_size]);
        }
        if self.offset >= MAX32 {
            wide.push(self.offset);
        }
        let extra = self.extra(&wide);
        let is_dir = self.item.kind == InputKind::Dir;
        let mut h = 0x0201_4b50u32.to_le_bytes().to_vec();
        // « Créé par » : Unix (3), norme 6.3. C'est ce qui rend les permissions lisibles.
        h.extend([63, 3]);
        h.extend(self.common(self.zip64));
        h.extend((extra.len() as u16).to_le_bytes());
        // Commentaire, disque, attributs internes : vides.
        h.extend([0; 6]);
        h.extend((self.item.mode << 16 | if is_dir { 0x10 } else { 0 }).to_le_bytes());
        h.extend((self.offset.min(MAX32) as u32).to_le_bytes());
        h.extend(self.name.as_bytes());
        h.extend(extra);
        h
    }
}

struct Zip<'a, W: Write + Seek> {
    out: BufWriter<W>,
    pos: u64,
    entries: Vec<Entry<'a>>,
}

impl<'a, W: Write + Seek> Zip<'a, W> {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.out.write_all(bytes)?;
        self.pos += bytes.len() as u64;
        Ok(())
    }

    fn write_next(
        &mut self,
        queue: &mut VecDeque<Pending<'a>>,
        tracker: &ProgressTracker,
        cancel: &CancelToken,
    ) -> Result<()> {
        cancel.check()?;
        match queue.pop_front() {
            None => {}
            Some(Pending::Begin(mut entry, key)) => {
                entry.offset = self.pos;
                entry.encryptor = key.map(|rx| receive(&rx)).transpose()?;
                tracker.set_current_file(&entry.item.archive_path);
                if entry.item.kind == InputKind::Dir {
                    self.write(&entry.local_header())?;
                }
                self.entries.push(*entry);
            }
            Some(Pending::Block(rx, last)) => {
                let block = receive(&rx)?;
                let raw = block.raw_len;
                self.write_block(block, last)?;
                if self.entries.last().is_some_and(|e| e.item.kind == InputKind::File) {
                    tracker.inc_bytes(raw);
                }
                tracker.inc_files(u64::from(last));
            }
        }
        Ok(())
    }

    fn write_block(&mut self, mut block: Block, last: bool) -> Result<()> {
        let Some(mut e) = self.entries.pop() else {
            return Err(Error::Other("block without an entry".into()));
        };
        let first = self.pos == e.offset;
        e.crc.combine(&block.crc);
        e.raw_size += block.raw_len;
        if let Some(enc) = &mut e.encryptor {
            enc.apply(&mut block.data);
            if first {
                block.data.splice(0..0, enc.prefix);
            }
            if last {
                block.data.extend(enc.tag());
            }
        }
        e.packed_size += block.data.len() as u64;
        if first {
            // Fichier d'un seul bloc : tout est connu, l'en-tête est déjà définitif.
            self.write(&e.local_header())?;
        }
        self.write(&block.data)?;
        if last {
            e.encryptor = None;
            if !e.zip64 && e.packed_size.max(e.raw_size) >= MAX32 {
                return Err(Error::Other(format!("{}: size changed while reading", e.name)));
            }
            if !first {
                self.out.seek(SeekFrom::Start(e.offset))?;
                self.out.write_all(&e.local_header())?;
                self.out.seek(SeekFrom::Start(self.pos))?;
            }
        }
        self.entries.push(e);
        Ok(())
    }

    fn finish(mut self) -> Result<W> {
        let start = self.pos;
        for e in std::mem::take(&mut self.entries) {
            self.write(&e.central_header())?;
            self.entries.push(e);
        }
        let (count, size) = (self.entries.len() as u64, self.pos - start);
        if count >= 0xFFFF || start >= MAX32 || size >= MAX32 {
            let record = self.pos;
            let mut end = 0x0606_4b50u32.to_le_bytes().to_vec();
            end.extend(44u64.to_le_bytes());
            end.extend([63, 3, 45, 0]);
            end.extend([0; 8]);
            for v in [count, count, size, start] {
                end.extend(v.to_le_bytes());
            }
            end.extend(0x0706_4b50u32.to_le_bytes());
            end.extend([0; 4]);
            end.extend(record.to_le_bytes());
            end.extend(1u32.to_le_bytes());
            self.write(&end)?;
        }
        let mut end = 0x0605_4b50u32.to_le_bytes().to_vec();
        end.extend([0; 4]);
        for _ in 0..2 {
            end.extend((count.min(0xFFFF) as u16).to_le_bytes());
        }
        for v in [size, start] {
            end.extend((v.min(MAX32) as u32).to_le_bytes());
        }
        end.extend([0; 2]);
        self.write(&end)?;
        self.out.into_inner().map_err(|e| e.into_error().into())
    }
}

fn dos_time(unix: i64) -> (u16, u16) {
    let t = DateTime::from_timestamp(unix, 0).unwrap_or_default().with_timezone(&Local);
    match t.year() {
        ..1980 => (0, 1 << 5 | 1),
        y @ 1980..=2107 => (
            (t.hour() << 11 | t.minute() << 5 | (t.second() / 2)) as u16,
            ((y as u32 - 1980) << 9 | t.month() << 5 | t.day()) as u16,
        ),
        _ => (0xBF7D, 0xFF9F),
    }
}

/// Chiffrement WinZip : AES-256 en mode compteur, puis HMAC-SHA1 du texte chiffré.
struct Encryptor {
    cipher: Aes256,
    mac: Hmac<Sha1>,
    pos: u64,
    /// Sel aléatoire, puis deux octets qui permettent de repérer un mauvais mot de passe.
    prefix: [u8; 18],
}

impl Encryptor {
    fn new(password: &str) -> Result<Self> {
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).map_err(|e| Error::Other(e.to_string()))?;
        let mut keys = [0u8; 66];
        pbkdf2::pbkdf2_hmac::<Sha1>(password.as_bytes(), &salt, 1000, &mut keys);
        let bad_key = |_| Error::Other("invalid key length".into());
        let mut prefix = [0u8; 18];
        prefix[..16].copy_from_slice(&salt);
        prefix[16..].copy_from_slice(&keys[64..]);
        Ok(Self {
            cipher: Aes256::new_from_slice(&keys[..32]).map_err(bad_key)?,
            mac: <Hmac<Sha1> as KeyInit>::new_from_slice(&keys[32..64]).map_err(bad_key)?,
            pos: 0,
            prefix,
        })
    }

    fn apply(&mut self, data: &mut [u8]) {
        const BATCH: usize = 64;
        let mut rest = &mut *data;
        while !rest.is_empty() {
            let skip = (self.pos % 16) as usize;
            let first = u128::from(self.pos / 16) + 1;
            let mut stream = [AesBlock::<Aes256>::default(); BATCH];
            for (i, block) in stream.iter_mut().enumerate() {
                *block = (first + i as u128).to_le_bytes().into();
            }
            self.cipher.encrypt_blocks(&mut stream);
            let mut key = [0u8; BATCH * 16];
            for (dst, block) in key.as_chunks_mut::<16>().0.iter_mut().zip(&stream) {
                dst.copy_from_slice(block);
            }
            let n = rest.len().min(key.len() - skip);
            let (now, later) = rest.split_at_mut(n);
            for (byte, k) in now.iter_mut().zip(&key[skip..]) {
                *byte ^= k;
            }
            self.pos += n as u64;
            rest = later;
        }
        self.mac.update(data);
    }

    fn tag(&self) -> [u8; 10] {
        let full = self.mac.clone().finalize().into_bytes();
        std::array::from_fn(|i| full[i])
    }
}
