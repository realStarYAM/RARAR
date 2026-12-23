//! Ce qui dépend du système. Porter RARAR sur Windows ou Linux commence ici.

use std::fs::{self, File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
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

/// Date de Windows (centaines de nanosecondes depuis 1601) en secondes Unix.
pub fn from_filetime(t: u64) -> i64 {
    (t / 10_000_000) as i64 - 11_644_473_600
}

/// Date de modification, en secondes depuis 1970.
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

/// Crée un lien vers `target`, chemin relatif séparé par des `/` et déjà contrôlé.
pub fn symlink(target: &str, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        use windows_sys::Win32::Foundation::ERROR_PRIVILEGE_NOT_HELD;
        let target = PathBuf::from(windows_link_target(target));
        // Windows distingue les liens vers un dossier de ceux vers un fichier.
        let is_dir = link.parent().is_some_and(|p| p.join(&target).is_dir());
        let made = if is_dir { symlink_dir(&target, link) } else { symlink_file(&target, link) };
        // Créer un lien demande le mode développeur ou un compte administrateur.
        made.map_err(|e| match e.raw_os_error() {
            Some(code) if code == ERROR_PRIVILEGE_NOT_HELD as i32 => io::ErrorKind::Unsupported.into(),
            _ => e,
        })
    }
}

/// Windows fixe le type d'un lien à sa création, d'après sa cible. Si celle-ci est un autre lien créé
/// ensuite, un lien vers un dossier passe pour un lien vers un fichier : on le refait. `true` si c'est le cas.
pub fn retype_symlink(target: &str, link: &Path) -> io::Result<bool> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        let leads_to_dir = |p: &Path| p.join(windows_link_target(target)).is_dir();
        if link.symlink_metadata()?.file_type().is_symlink_file() && link.parent().is_some_and(leads_to_dir) {
            fs::remove_file(link)?;
            return symlink(target, link).map(|()| true);
        }
    }
    let _ = (target, link);
    Ok(false)
}

/// Retire un fichier ou un lien, sans suivre celui-ci. Windows retire un lien vers un dossier comme un dossier.
pub fn remove_file_or_link(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        if path.symlink_metadata()?.file_type().is_symlink_dir() {
            return fs::remove_dir(path);
        }
    }
    fs::remove_file(path)
}

/// Emplacement sur le disque d'une entrée au chemin déjà normalisé.
///
/// Sous Windows, `a:b` écrirait dans un flux caché du fichier `a`, `nul.txt` désigne un
/// périphérique et `x.` devient `x` : ces noms sont adaptés, comme le fait l'Explorateur.
pub fn disk_path(root: &Path, entry: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    if cfg!(windows) {
        path.extend(entry.split('/').map(windows_name));
    } else {
        path.push(entry);
    }
    path
}

/// Cible d'un lien sous Windows : ses noms sont adaptés comme ceux des fichiers extraits par
/// `disk_path`, sinon un lien vers `aux.txt` ne mènerait pas au fichier `_aux.txt`.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_link_target(target: &str) -> String {
    let adapt = |s: &str| if s == ".." { s.to_owned() } else { windows_name(s) };
    let parts: Vec<_> = target.split('/').filter(|s| !matches!(*s, "" | ".")).map(adapt).collect();
    if parts.is_empty() { ".".into() } else { parts.join("\\") }
}

/// Nom de fichier accepté par Windows, le plus proche possible de `segment`.
pub fn windows_name(segment: &str) -> String {
    let mut name: String = segment
        .chars()
        .map(|c| if c < ' ' || "<>:\"|?*\\".contains(c) { '_' } else { c })
        .collect();
    let kept = name.trim_end_matches(['.', ' ']).len();
    if kept < name.len() {
        let dropped = name.len() - kept;
        name.replace_range(kept.., &"_".repeat(dropped));
    }
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p).is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
    });
    if numbered || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        name.insert(0, '_');
    }
    name
}

/// Un antivirus ou l'indexation ouvre souvent un fichier à l'instant où il est écrit, et Windows
/// refuse alors de le renommer. On insiste une demi-seconde avant d'abandonner.
fn retry_if_busy(mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    if cfg!(windows) {
        for _ in 0..10 {
            match action() {
                // Accès refusé, ou fichier utilisé par un autre programme.
                Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                result => return result,
            }
        }
    }
    action()
}

/// Renomme en remplaçant ce qui porte déjà ce nom.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    retry_if_busy(|| fs::rename(from, to))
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
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
        let (a, b) = (long_path(from)?, long_path(to)?);
        // Sans MOVEFILE_REPLACE_EXISTING, l'appel échoue si le nom est pris, sur tous les disques.
        // SAFETY: les deux chaînes sont terminées par un zéro et vivent jusqu'à la fin de l'appel.
        retry_if_busy(|| match unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 0) } {
            0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        })
    }
    #[cfg(not(windows))]
    rename_one_at_a_time(from, to)
}

/// Chemin absolu sans la limite de 260 caractères, terminé par un zéro.
#[cfg(windows)]
fn long_path(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let path = std::path::absolute(path)?;
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let slashes = [u16::from(b'\\'); 2];
    let prefix = match wide.starts_with(&slashes) {
        // Déjà `\\?\…` ou `\\.\…`.
        true if matches!(wide.get(2), Some(&c) if c == u16::from(b'?') || c == u16::from(b'.')) => "",
        true => r"\\?\UNC",
        false => r"\\?\",
    };
    let rest = if prefix.ends_with('C') { &wide[1..] } else { &wide[..] };
    Ok(prefix.encode_utf16().chain(rest.iter().copied()).chain([0]).collect())
}

#[cfg(not(windows))]
fn rename_one_at_a_time(from: &Path, to: &Path) -> io::Result<()> {
    // Certains disques (exFAT, réseau) n'ont pas de renommage exclusif : au moins, les travaux
    // de RARAR passent ici un par un.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    if to.symlink_metadata().is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}

/// Marque de l'archive venue d'Internet : quarantaine de macOS, « Mark of the Web » de Windows.
/// Elle doit suivre les fichiers extraits, sinon un programme téléchargé échapperait à Gatekeeper
/// ou à SmartScreen.
pub fn quarantine_of(path: &Path) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    {
        xattr::get(path, "com.apple.quarantine").ok().flatten()
    }
    #[cfg(windows)]
    {
        // Un flux de cette taille n'a rien de normal ; on n'en lit que le début.
        let mut mark = Vec::new();
        File::open(zone_stream(path)).ok()?.take(4096).read_to_end(&mut mark).ok()?;
        (!mark.is_empty()).then_some(mark)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = path;
        None
    }
}

#[cfg(windows)]
fn zone_stream(path: &Path) -> PathBuf {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    stream.into()
}

pub fn set_quarantine(path: &Path, value: &[u8]) {
    #[cfg(target_os = "macos")]
    let _ = xattr::set(path, "com.apple.quarantine", value);
    #[cfg(windows)]
    if path.is_file() {
        let _ = fs::write(zone_stream(path), value);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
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
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        // SAFETY: une structure d'entiers, dont la taille est donnée comme demandé.
        unsafe {
            let mut status: MEMORYSTATUSEX = std::mem::zeroed();
            status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut status) != 0 {
                return status.ullTotalPhys;
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_adapted_to_windows() {
        for (raw, safe) in [
            ("rapport.pdf", "rapport.pdf"),
            ("été ❤️.txt", "été ❤️.txt"),
            ("12:30.log", "12_30.log"),
            ("a.txt:cache", "a.txt_cache"),
            ("fin. . ", "fin____"),
            (".. ", "___"),
            ("...", "___"),
            ("nul", "_nul"),
            ("AUX.c", "_AUX.c"),
            ("com1.tar.gz", "_com1.tar.gz"),
            ("com10", "com10"),
            ("console", "console"),
            ("a\u{1}b?", "a_b_"),
        ] {
            assert_eq!(windows_name(raw), safe, "{raw:?}");
        }
    }

    #[test]
    fn link_targets_follow_adapted_names() {
        for (raw, safe) in [
            ("aux.txt", "_aux.txt"),
            ("../nul.d/a:b?.txt", r"..\_nul.d\a_b_.txt"),
            ("./d//été.txt", r"d\été.txt"),
            ("d/", "d"),
            ("..", ".."),
            ("./", "."),
            ("x/... /y", r"x\____\y"),
        ] {
            assert_eq!(windows_link_target(raw), safe, "{raw:?}");
        }
    }

    #[test]
    fn rename_never_replaces() {
        let t = tempfile::TempDir::new().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        assert_eq!(rename_new(&a, &b).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&b).unwrap(), b"b");
        rename_new(&a, &t.path().join("c")).unwrap();
        // Au-delà de la limite historique de 260 caractères.
        let deep = t.path().join("d".repeat(120)).join("e".repeat(120));
        fs::create_dir_all(&deep).unwrap();
        rename_new(&b, &deep.join("f".repeat(100))).unwrap();
    }

    #[test]
    fn memory_is_measured() {
        assert!(physical_memory() > 512 << 20);
    }
}
