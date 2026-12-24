//! RAR et RAR5, en lecture seule, par la bibliothèque UnRAR officielle (© Alexander Roshal).
//!
//! UnRAR peut servir à tout logiciel qui lit des archives RAR, mais pas à recréer l'algorithme
//! de compression RAR, qui est propriétaire. D'où l'absence de création de RAR.
//!
//! RustyRAR chargeait chaque fichier entier en mémoire ; ici les données arrivent au fil de l'eau,
//! ce qui permet la progression, la pause et l'annulation à l'intérieur d'un gros fichier.

use libc::{c_int, c_uint, wchar_t};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use unrar_sys as sys;

use super::rar_sys::{self, HeaderData, OpenData};
use super::{Item, Output, Walk, build_listing, listable};
use crate::error::{Error, Result};
use crate::extractor::FileAttributes;
use crate::model::{ArchiveEntry, ArchiveFormat, ArchiveListing};
use crate::platform::{S_IFLNK, S_IFMT, from_filetime};
use crate::progress::{CancelToken, ProgressTracker};
use crate::security::normalize;

const HOST_UNIX: c_uint = 3;
const NAME_MAX: usize = 8192;
const REDIR_UNIX_SYMLINK: c_uint = 1;
const REDIR_WINDOWS_SYMLINK: c_uint = 2;
const REDIR_JUNCTION: c_uint = 3;
const REDIR_HARDLINK: c_uint = 4;
const REDIR_FILE_COPY: c_uint = 5;

fn to_wide(s: &str) -> Vec<wchar_t> {
    #[cfg(windows)]
    return s.encode_utf16().chain([0]).collect();
    #[cfg(not(windows))]
    s.chars().map(|c| c as wchar_t).chain([0]).collect()
}

fn from_wide(s: &[wchar_t]) -> String {
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    #[cfg(windows)]
    return String::from_utf16_lossy(&s[..end]);
    // `wchar_t` est signé sur Mac et Linux x64, mais déjà un `u32` sur Linux ARM64.
    #[cfg(not(windows))]
    #[allow(clippy::unnecessary_cast)]
    s[..end].iter().map(|&c| char::from_u32(c as u32).unwrap_or('\u{FFFD}')).collect()
}

/// Ce que la fonction de rappel d'UnRAR peut atteindre.
struct Context<'a> {
    password: Option<Vec<wchar_t>>,
    password_asked: bool,
    missing_volume: Option<String>,
    output: Option<Box<dyn Output + 'a>>,
    progress: Option<(&'a ProgressTracker, &'a CancelToken)>,
    failure: Option<Error>,
}

extern "C" fn callback(msg: sys::UINT, user: sys::LPARAM, p1: sys::LPARAM, p2: sys::LPARAM) -> c_int {
    // SAFETY: `user` est le `Context` d'une `Rar` vivante, et UnRAR n'appelle cette fonction que
    // depuis le thread qui l'utilise, pendant un appel où Rust ne garde aucune référence dessus.
    let ctx = unsafe { &mut *(user as *mut Context<'_>) };
    match msg {
        sys::UCM_PROCESSDATA => {
            // SAFETY: UnRAR garantit `p2` octets lisibles à l'adresse `p1`.
            let data = unsafe { std::slice::from_raw_parts(p1 as *const u8, p2 as usize) };
            // Une panique ne doit pas traverser le code C++.
            let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<()> {
                if let Some((tracker, cancel)) = ctx.progress {
                    cancel.check()?;
                    if let Some(out) = &mut ctx.output {
                        out.write_all(data)?;
                        tracker.inc_bytes(data.len() as u64);
                    }
                }
                Ok(())
            }));
            match step {
                Ok(Ok(())) => 1,
                Ok(Err(e)) => {
                    ctx.failure = Some(e);
                    -1
                }
                Err(_) => {
                    ctx.failure = Some(Error::Other("internal error".into()));
                    -1
                }
            }
        }
        sys::UCM_NEEDPASSWORDW => {
            ctx.password_asked = true;
            let Some(password) = &ctx.password else { return -1 };
            let capacity = p2 as usize;
            if capacity == 0 {
                return -1;
            }
            let n = password.len().min(capacity);
            // SAFETY: UnRAR fournit un tampon de `p2` caractères larges à l'adresse `p1`.
            unsafe {
                let buf = p1 as *mut wchar_t;
                ptr::copy_nonoverlapping(password.as_ptr(), buf, n);
                *buf.add(n - 1) = 0;
            }
            1
        }
        sys::UCM_CHANGEVOLUMEW if p2 == sys::RAR_VOL_ASK => {
            // SAFETY: `p1` pointe sur un nom terminé par zéro, dans un tampon d'au moins 1024 cases.
            let name = unsafe { from_wide(std::slice::from_raw_parts(p1 as *const wchar_t, 1024)) };
            ctx.missing_volume = Some(name);
            -1
        }
        // Demande de repli en caractères étroits, après le refus ci-dessus.
        sys::UCM_CHANGEVOLUME if p2 == sys::RAR_VOL_ASK => -1,
        sys::UCM_NEEDPASSWORD => -1,
        _ => 0,
    }
}

struct Rar<'a> {
    handle: *const sys::Handle,
    flags: c_uint,
    /// Alloué à part et manipulé par pointeur : UnRAR en garde l'adresse.
    ctx: *mut Context<'a>,
}

struct Header {
    path: String,
    is_dir: bool,
    size: u64,
    packed: u64,
    encrypted: bool,
    crc32: u32,
    attributes: FileAttributes,
    redirection: c_uint,
    link: String,
}

impl<'a> Rar<'a> {
    fn open(
        path: &Path,
        password: Option<&str>,
        mode: c_uint,
        progress: Option<(&'a ProgressTracker, &'a CancelToken)>,
    ) -> Result<Self> {
        std::fs::File::open(path).map_err(Error::file(path))?;
        let wide = to_wide(&path.to_string_lossy());
        let ctx = Box::into_raw(Box::new(Context {
            password: password.map(to_wide),
            password_asked: false,
            missing_volume: None,
            output: None,
            progress,
            failure: None,
        }));
        // SAFETY: des entiers à zéro, des pointeurs nuls et un `Option` de fonction vide.
        let mut data: OpenData = unsafe { std::mem::zeroed() };
        data.arc_name_w = wide.as_ptr();
        // Un nom Linux n'est pas toujours de l'UTF-8 : UnRAR le reçoit alors tel quel.
        #[cfg(target_os = "linux")]
        let raw = {
            use std::os::unix::ffi::OsStrExt;
            std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap_or_default()
        };
        #[cfg(target_os = "linux")]
        if path.to_str().is_none() {
            (data.arc_name, data.arc_name_w) = (raw.as_ptr(), ptr::null());
        }
        data.open_mode = mode;
        data.callback = Some(callback);
        data.user_data = ctx as sys::LPARAM;
        // SAFETY: `wide` et `raw` survivent à l'appel, et `ctx` à l'archive.
        let handle = unsafe { rar_sys::open(&mut data) };
        let rar = Self { handle, flags: data.flags, ctx };
        match data.open_result as c_int {
            sys::ERAR_SUCCESS if !handle.is_null() => Ok(rar),
            code => Err(rar.error(code)),
        }
    }

    fn ctx(&mut self) -> &mut Context<'a> {
        // SAFETY: `ctx` vient de `Box::into_raw` et n'est libéré que par `Drop`.
        unsafe { &mut *self.ctx }
    }

    fn next(&mut self) -> Result<Option<Header>> {
        // Le champ de base s'arrête à 1024 caractères ; celui-ci accepte les chemins plus longs.
        let mut name = vec![0 as wchar_t; NAME_MAX];
        let mut link = vec![0 as wchar_t; NAME_MAX];
        // SAFETY: uniquement des entiers à zéro et des pointeurs nuls.
        let mut h: Box<HeaderData> = unsafe { Box::new(std::mem::zeroed()) };
        h.file_name_ex = name.as_mut_ptr();
        h.file_name_ex_size = NAME_MAX as c_uint;
        h.redir_name = link.as_mut_ptr();
        h.redir_name_size = NAME_MAX as c_uint;
        // SAFETY: archive ouverte ; `h`, `name` et `link` sont valides pendant l'appel.
        match unsafe { rar_sys::read_header(self.handle, &mut h) } {
            sys::ERAR_SUCCESS => {}
            sys::ERAR_END_ARCHIVE => return Ok(None),
            code => return Err(self.error(code)),
        }
        let filetime = u64::from(h.mtime_high) << 32 | u64::from(h.mtime_low);
        let mode = (h.host_os == HOST_UNIX && h.file_attr & 0o777 != 0).then_some(h.file_attr);
        let mut redirection = h.redir_type;
        if redirection == 0 && mode.is_some_and(|m| m & S_IFMT == S_IFLNK) {
            redirection = REDIR_UNIX_SYMLINK;
        }
        Ok(Some(Header {
            path: from_wide(&name),
            is_dir: h.flags & sys::RHDF_DIRECTORY != 0,
            size: u64::from(h.unp_size_high) << 32 | u64::from(h.unp_size),
            packed: u64::from(h.pack_size_high) << 32 | u64::from(h.pack_size),
            encrypted: h.flags & sys::RHDF_ENCRYPTED != 0,
            crc32: h.file_crc,
            attributes: FileAttributes {
                mode,
                modified: (filetime != 0).then(|| from_filetime(filetime)),
            },
            redirection,
            link: from_wide(&link),
        }))
    }

    /// `RAR_TEST` décode et vérifie sans rien écrire : c'est notre fonction de rappel qui écrit.
    fn process(&mut self, operation: c_int) -> Result<()> {
        // SAFETY: archive ouverte, positionnée sur un en-tête lu par `next`.
        let code = unsafe {
            rar_sys::process_file(self.handle, operation, ptr::null())
        };
        match code {
            sys::ERAR_SUCCESS => Ok(()),
            code => Err(self.error(code)),
        }
    }

    /// Un lien RAR 4 garde sa cible dans ses données, et UnRAR ne les livre pas : il faut lui
    /// faire créer le lien, dans un dossier temporaire, puis le lire. Vide s'il s'y refuse, ce qui
    /// est toujours le cas sous Windows (`ExtractSymlink`, dans `extinfo.cpp`) : le lien est alors
    /// laissé de côté et compté dans le résumé.
    fn old_link_target(&mut self) -> Result<String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("rarar-link-{}-{n}", std::process::id()));
        std::fs::create_dir(&dir).map_err(Error::file(&dir))?;
        let link = dir.join("link");
        let wide = to_wide(&link.to_string_lossy());
        // SAFETY: archive ouverte, positionnée sur un en-tête ; `wide` survit à l'appel.
        let code = unsafe {
            rar_sys::process_file(self.handle, sys::RAR_EXTRACT, wide.as_ptr())
        };
        let target = std::fs::read_link(&link);
        let _ = std::fs::remove_dir_all(&dir);
        match (code, target) {
            (sys::ERAR_SUCCESS, Ok(target)) => Ok(target.to_string_lossy().into_owned()),
            (sys::ERAR_SUCCESS | sys::ERAR_ECREATE, _) => Ok(String::new()),
            (code, _) => Err(self.error(code)),
        }
    }

    fn error(&self, code: c_int) -> Error {
        // SAFETY: voir `ctx()` ; aucune autre référence n'est active ici.
        let ctx = unsafe { &mut *self.ctx };
        if let Some(e) = ctx.failure.take() {
            return e;
        }
        if let Some(volume) = ctx.missing_volume.take() {
            return Error::MissingVolume(volume);
        }
        let has_password = ctx.password.is_some();
        match code {
            sys::ERAR_MISSING_PASSWORD => Error::PasswordRequired,
            sys::ERAR_BAD_PASSWORD => Error::InvalidPassword,
            // RAR4 ne sait pas vérifier un mot de passe : il ne voit que des données illisibles.
            _ if ctx.password_asked && !has_password => Error::PasswordRequired,
            sys::ERAR_BAD_DATA | sys::ERAR_BAD_ARCHIVE if ctx.password_asked => Error::InvalidPassword,
            sys::ERAR_BAD_DATA => Error::Corrupt("checksum mismatch".into()),
            sys::ERAR_BAD_ARCHIVE => Error::Corrupt("not a RAR archive".into()),
            sys::ERAR_UNKNOWN_FORMAT => Error::Unsupported("newer RAR format".into()),
            sys::ERAR_NO_MEMORY => Error::Other("not enough memory for this RAR archive".into()),
            code => Error::Corrupt(format!("UnRAR error {code}")),
        }
    }
}

impl Drop for Rar<'_> {
    fn drop(&mut self) {
        // SAFETY: fermeture unique, puis libération du contexte qu'UnRAR n'utilise plus.
        unsafe {
            if !self.handle.is_null() {
                sys::RARCloseArchive(self.handle);
            }
            drop(Box::from_raw(self.ctx));
        }
    }
}

/// Ouvre l'archive ; si c'est un volume du milieu, repart du premier.
fn open_first<'a>(
    path: &Path,
    password: Option<&str>,
    mode: c_uint,
    progress: Option<(&'a ProgressTracker, &'a CancelToken)>,
) -> Result<Rar<'a>> {
    let rar = Rar::open(path, password, mode, progress)?;
    if rar.flags & sys::ROADF_VOLUME != 0 && rar.flags & sys::ROADF_FIRSTVOLUME == 0 {
        // Les RAR très anciens n'ont pas ce drapeau : on ne se fie qu'au nom.
        if let Some(first) = first_volume(path) {
            if !first.exists() {
                let name = first.file_name().unwrap_or_default().to_string_lossy();
                return Err(Error::MissingVolume(name.into_owned()));
            }
            return Rar::open(&first, password, mode, progress);
        }
    }
    Ok(rar)
}

/// `film.part07.rar` → `film.part01.rar`, `film.r03` → `film.rar`. `None` si c'est déjà lui.
fn first_volume(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let lower = name.to_ascii_lowercase();
    if let Some(stem) = lower.strip_suffix(".rar") {
        let start = stem.rfind(".part")? + 5;
        let digits = &stem[start..];
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let one = format!("{:0width$}", 1, width = digits.len());
        return (digits != one)
            .then(|| path.with_file_name(format!("{}{one}{}", &name[..start], &name[stem.len()..])));
    }
    let ext = lower.rsplit('.').next()?;
    (ext.len() == 3 && ext.starts_with('r') && ext[1..].bytes().all(|b| b.is_ascii_digit()))
        .then(|| path.with_extension("rar"))
}

pub fn list(path: &Path, password: Option<&str>) -> Result<ArchiveListing> {
    let mut rar = open_first(path, password, sys::RAR_OM_LIST, None)?;
    let solid = rar.flags & sys::ROADF_SOLID != 0;
    let mut entries = Vec::new();
    while let Some(h) = rar.next()? {
        if let Some(path) = listable(&h.path) {
            entries.push(ArchiveEntry {
                path,
                is_dir: h.is_dir,
                is_link: matches!(h.redirection, 1..=4),
                size: Some(h.size),
                compressed_size: Some(h.packed),
                modified: h.attributes.modified,
                encrypted: h.encrypted,
                method: None,
                crc32: Some(h.crc32),
            });
        }
        rar.process(sys::RAR_SKIP)?;
    }
    // Un RAR vide n'existe pas : c'est un fichier coupé, ce qu'UnRAR ne signale pas.
    if entries.is_empty() {
        return Err(Error::Corrupt("truncated RAR archive".into()));
    }
    build_listing(path, ArchiveFormat::Rar, solid, entries)
}

pub fn walk(w: &Walk<'_>) -> Result<()> {
    let listing = list(w.archive, w.password)?;
    let wanted: Vec<_> = listing.entries.iter().filter(|e| w.handler.wants(&e.path)).collect();
    let files = wanted.iter().filter(|e| !e.is_dir);
    w.tracker.set_totals(files.clone().count() as u64, files.filter_map(|e| e.size).sum());
    let mut remaining = wanted.len();
    // Dans une archive solide, sauter un fichier oblige à le décoder. `RAR_TEST` le fait en
    // passant par notre fonction de rappel, donc en restant annulable.
    let skip = if listing.solid { sys::RAR_TEST } else { sys::RAR_SKIP };

    let mut rar =
        open_first(w.archive, w.password, sys::RAR_OM_EXTRACT, Some((w.tracker, w.cancel)))?;
    while remaining > 0 && let Some(h) = rar.next()? {
        w.cancel.check()?;
        let path = normalize(&h.path)?;
        if path.is_empty() || !w.handler.wants(&path) {
            rar.process(if h.is_dir { sys::RAR_SKIP } else { skip })?;
            continue;
        }
        remaining -= 1;
        if h.is_dir {
            w.handler.item(&path, Item::Dir, h.attributes)?;
            rar.process(sys::RAR_SKIP)?;
            continue;
        }
        w.tracker.set_current_file(&path);
        match h.redirection {
            0 => {
                let out = w.handler.open(&path, Some(h.size), h.attributes)?;
                if out.is_some() {
                    rar.ctx().output = out;
                    rar.process(sys::RAR_TEST)?;
                    if let Some(out) = rar.ctx().output.take() {
                        out.finish()?;
                    }
                } else {
                    w.tracker.inc_bytes(h.size);
                    rar.process(skip)?;
                }
            }
            REDIR_HARDLINK | REDIR_FILE_COPY => {
                let source = normalize(&h.link)?;
                w.handler.item(&path, Item::Hardlink(&source), h.attributes)?;
                w.tracker.inc_bytes(h.size);
                rar.process(sys::RAR_SKIP)?;
            }
            REDIR_UNIX_SYMLINK | REDIR_WINDOWS_SYMLINK | REDIR_JUNCTION => {
                let link = if h.link.is_empty() {
                    rar.old_link_target()?
                } else {
                    rar.process(sys::RAR_SKIP)?;
                    h.link
                };
                w.handler.item(&path, Item::Symlink(&link.replace('\\', "/")), h.attributes)?;
            }
            _ => {
                w.handler.item(&path, Item::Special, h.attributes)?;
                rar.process(sys::RAR_SKIP)?;
            }
        }
        w.tracker.inc_files(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_first_volume() {
        let f = |s: &str| first_volume(Path::new(s)).map(|p| p.to_string_lossy().replace('\\', "/"));
        assert_eq!(f("/a/film.part07.rar").as_deref(), Some("/a/film.part01.rar"));
        assert_eq!(f("/a/Film.PART3.RAR").as_deref(), Some("/a/Film.PART1.RAR"));
        assert_eq!(f("/a/film.r03").as_deref(), Some("/a/film.rar"));
        assert_eq!(f("/a/film.part1.rar"), None);
        assert_eq!(f("/a/film.rar"), None);
        assert_eq!(f("/a/compartment.rar"), None);
    }
}
