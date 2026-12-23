//! Ce qui dépend du système. Porter RARAR sur Windows ou Linux commence ici.

use std::fs::{self, File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

pub const S_IFMT: u32 = 0o170000;
pub const S_IFLNK: u32 = 0o120000;
pub const S_IFREG: u32 = 0o100000;
pub const S_IFDIR: u32 = 0o040000;

/// Mode Unix complet du fichier. Hors Unix, une valeur courante.
pub fn unix_mode(meta: &Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.mode()
    }
    #[cfg(not(unix))]
    if meta.is_dir() { S_IFDIR | 0o755 } else { S_IFREG | 0o644 }
}

/// Date de modification, en secondes depuis 1970.
/// Date de Windows (centaines de nanosecondes depuis 1601) en secondes Unix.
pub fn from_filetime(t: u64) -> i64 {
    (t / 10_000_000) as i64 - 11_644_473_600
}

pub fn modified(meta: &Metadata) -> i64 {
    match meta.modified().map(|t| t.duration_since(UNIX_EPOCH)) {
        Ok(Ok(after)) => after.as_secs() as i64,
        Ok(Err(before)) => -(before.duration().as_secs() as i64),
        Err(_) => 0,
    }
}

pub fn set_modified(path: &Path, secs: i64) -> io::Result<()> {
    let offset = Duration::from_secs(secs.unsigned_abs());
    let time = if secs >= 0 { UNIX_EPOCH.checked_add(offset) } else { UNIX_EPOCH.checked_sub(offset) };
    let time = time.ok_or(io::ErrorKind::InvalidInput)?;
    fs::set_times(path, fs::FileTimes::new().set_modified(time))
}

/// Applique les permissions, sans jamais transmettre setuid, setgid ni sticky,
/// et en laissant toujours au propriétaire l'accès à ce qu'il vient d'extraire.
pub fn set_mode(path: &Path, mode: u32, is_dir: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let keep = if is_dir { 0o700 } else { 0o400 };
        fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o777 | keep))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode, is_dir, fs::metadata::<&Path>);
        Ok(())
    }
}

pub fn symlink(target: &str, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(not(unix))]
    {
        // Sous Windows, créer un lien demande un privilège particulier.
        let _ = (target, link);
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Renomme sans jamais remplacer : erreur `AlreadyExists` si le nom est déjà pris.
/// `fs::rename`, lui, écrase sans prévenir.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(io::Error::from);
        let (a, b) = (c(from)?, c(to)?);
        // SAFETY: les deux chaînes sont terminées par un zéro et vivent jusqu'à la fin de l'appel.
        #[cfg(target_os = "macos")]
        let result = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_EXCL) };
        #[cfg(target_os = "linux")]
        let result = unsafe {
            let (cwd, exclusive) = (libc::AT_FDCWD, libc::RENAME_NOREPLACE);
            libc::syscall(libc::SYS_renameat2, cwd, a.as_ptr(), cwd, b.as_ptr(), exclusive)
        };
        if result == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        let unsupported = [libc::ENOTSUP, libc::EOPNOTSUPP, libc::EINVAL, libc::ENOSYS];
        if !error.raw_os_error().is_some_and(|code| unsupported.contains(&code)) {
            return Err(error);
        }
    }
    // Certains disques (exFAT, réseau) n'ont pas de renommage exclusif : au moins, les travaux
    // de RARAR passent ici un par un.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    if to.symlink_metadata().is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}

/// Marque de quarantaine de l'archive (fichier venu d'Internet). Elle doit suivre les fichiers
/// extraits, sinon une app téléchargée échapperait à Gatekeeper.
pub fn quarantine_of(path: &Path) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    {
        xattr::get(path, "com.apple.quarantine").ok().flatten()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

pub fn set_quarantine(path: &Path, value: &[u8]) {
    #[cfg(target_os = "macos")]
    let _ = xattr::set(path, "com.apple.quarantine", value);
    #[cfg(not(target_os = "macos"))]
    let _ = (path, value);
}

/// Mémoire physique en octets.
pub fn physical_memory() -> u64 {
    #[cfg(unix)]
    {
        // SAFETY: sysconf ne lit que ses arguments.
        let (pages, size) =
            unsafe { (libc::sysconf(libc::_SC_PHYS_PAGES), libc::sysconf(libc::_SC_PAGESIZE)) };
        if pages > 0 && size > 0 {
            return pages as u64 * size as u64;
        }
    }
    8 << 30
}

pub fn thread_count(requested: usize) -> usize {
    if requested > 0 {
        requested
    } else {
        std::thread::available_parallelism().map_or(4, |n| n.get())
    }
}

/// Réserve de threads. Sur Apple Silicon, la classe « user-initiated » demande au système
/// de privilégier les cœurs performants.
pub fn worker_pool(threads: usize) -> crate::Result<rayon::ThreadPool> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|i| format!("rarar-{i}"))
        .start_handler(|_| boost_current_thread())
        .build()
        .map_err(|e| crate::Error::Other(e.to_string()))
}

pub fn boost_current_thread() {
    #[cfg(target_os = "macos")]
    // SAFETY: ne concerne que le thread appelant.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INITIATED, 0);
    }
}

/// Fichier lisible par plusieurs threads à la fois : chaque clone a sa propre position.
#[derive(Clone)]
pub struct SharedFile {
    file: Arc<File>,
    pos: u64,
    len: u64,
}

impl SharedFile {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        Ok(Self { file: Arc::new(file), pos: 0, len })
    }
}

impl Read for SharedFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(&*self.file, buf, self.pos)?;
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_read(&*self.file, buf, self.pos)?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for SharedFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.len.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = pos.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}
