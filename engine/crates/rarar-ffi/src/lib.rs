//! Interface C du moteur : voir `include/rarar.h`.
//!
//! Aucune panique ne traverse cette frontière.

use rarar_core::*;
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Serialize, Clone)]
struct Failure {
    code: &'static str,
    message: String,
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        Self { code: e.code(), message: e.to_string() }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Reply<T> {
    Ok(T),
    Error(Failure),
}

#[derive(Deserialize)]
#[serde(tag = "kind", content = "options", rename_all = "snake_case")]
enum Request {
    Create(CreateOptions),
    Extract(ExtractOptions),
    #[serde(rename_all = "camelCase")]
    Test {
        archive_path: PathBuf,
        #[serde(default)]
        password: Option<String>,
        #[serde(default)]
        threads: usize,
    },
}

#[derive(Serialize)]
struct Status<'a> {
    state: &'static str,
    progress: ProgressEvent,
    summary: Option<&'a OperationSummary>,
    error: Option<&'a Failure>,
}

type Outcome = std::result::Result<OperationSummary, Failure>;

pub struct RararJob {
    tracker: Arc<ProgressTracker>,
    cancel: CancelToken,
    outcome: Arc<Mutex<Option<Outcome>>>,
    thread: Option<JoinHandle<()>>,
}

fn internal_error() -> Failure {
    Failure { code: "other", message: "internal error".into() }
}

fn to_c(value: &impl Serialize) -> *mut c_char {
    let json = serde_json::to_vec(value)
        .unwrap_or_else(|_| br#"{"error":{"code":"other","message":"encoding"}}"#.to_vec());
    // Le JSON échappe le caractère nul : cette conversion ne peut pas échouer.
    CString::new(json).map_or(ptr::null_mut(), CString::into_raw)
}

/// # Safety
/// `s` doit être nul ou désigner une chaîne C valide pendant `'a`.
unsafe fn from_c<'a>(s: *const c_char) -> Option<&'a str> {
    if s.is_null() {
        return None;
    }
    // SAFETY: garanti par l'appelant.
    unsafe { CStr::from_ptr(s) }.to_str().ok()
}

fn run(request: &str, tracker: &ProgressTracker, cancel: &CancelToken) -> Result<OperationSummary> {
    match serde_json::from_str(request).map_err(|e| Error::InvalidInput(e.to_string()))? {
        Request::Create(o) => create_archive(&o, tracker, cancel),
        Request::Extract(o) => extract_archive(&o, tracker, cancel),
        Request::Test { archive_path, password, threads } => {
            test_archive(&archive_path, password.as_deref(), threads, tracker, cancel)
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rarar_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

#[unsafe(no_mangle)]
pub extern "C" fn rarar_themes() -> *mut c_char {
    to_c(&themes::THEMES)
}

/// # Safety
/// `s` doit être nul ou venir de cette bibliothèque, et n'être libéré qu'une fois.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rarar_string_free(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: vient de `CString::into_raw` dans `to_c`.
        drop(unsafe { CString::from_raw(s) });
    }
}

/// # Safety
/// `path` et `password` doivent être nuls ou des chaînes C valides.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rarar_list(path: *const c_char, password: *const c_char) -> *mut c_char {
    // SAFETY: garanti par l'appelant.
    let (path, password) = unsafe { (from_c(path), from_c(password)) };
    let reply = catch_unwind(|| match path {
        Some(path) => match list_archive(Path::new(path), password) {
            Ok(listing) => Reply::Ok(listing),
            Err(e) => Reply::Error(e.into()),
        },
        None => Reply::Error(Error::InvalidInput("path".into()).into()),
    });
    to_c(&reply.unwrap_or_else(|_| Reply::Error(internal_error())))
}

/// # Safety
/// `path`, `entry` et `password` doivent être nuls ou des chaînes C valides.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rarar_preview(
    path: *const c_char,
    entry: *const c_char,
    password: *const c_char,
) -> *mut c_char {
    // SAFETY: garanti par l'appelant.
    let (path, entry, password) = unsafe { (from_c(path), from_c(entry), from_c(password)) };
    let reply = catch_unwind(|| match (path, entry) {
        (Some(path), Some(entry)) => match preview_entry(Path::new(path), entry, password) {
            Ok(content) => Reply::Ok(content),
            Err(e) => Reply::Error(e.into()),
        },
        _ => Reply::Error(Error::InvalidInput("path".into()).into()),
    });
    to_c(&reply.unwrap_or_else(|_| Reply::Error(internal_error())))
}

/// # Safety
/// `request` doit être nul ou une chaîne C valide.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rarar_job_start(request: *const c_char) -> *mut RararJob {
    // SAFETY: garanti par l'appelant.
    let request = unsafe { from_c(request) }.unwrap_or_default().to_owned();
    let tracker = Arc::new(ProgressTracker::silent("job"));
    let cancel = CancelToken::new();
    let outcome = Arc::new(Mutex::new(None));
    let thread = {
        let (tracker, cancel, outcome) = (tracker.clone(), cancel.clone(), outcome.clone());
        std::thread::Builder::new().name("rarar-job".into()).spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| run(&request, &tracker, &cancel)));
            let result = match result {
                Ok(r) => r.map_err(Failure::from),
                Err(_) => Err(internal_error()),
            };
            *outcome.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
        })
    };
    let thread = thread
        .inspect_err(|_| {
            *outcome.lock().unwrap_or_else(|e| e.into_inner()) = Some(Err(internal_error()));
        })
        .ok();
    Box::into_raw(Box::new(RararJob { tracker, cancel, outcome, thread }))
}

/// # Safety
/// `job` doit être nul ou venir de `rarar_job_start`, sans avoir été libéré.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rarar_job_poll(job: *const RararJob) -> *mut c_char {
    // SAFETY: garanti par l'appelant.
    let Some(job) = (unsafe { job.as_ref() }) else { return ptr::null_mut() };
    let outcome = job.outcome.lock().unwrap_or_else(|e| e.into_inner());
    let state = match &*outcome {
        None if job.cancel.is_paused() => "paused",
        None => "running",
        Some(Ok(_)) => "finished",
        Some(Err(f)) if f.code == "cancelled" => "cancelled",
        Some(Err(_)) => "failed",
    };
    to_c(&Status {
        state,
        progress: job.tracker.snapshot(),
        summary: outcome.as_ref().and_then(|o| o.as_ref().ok()),
        error: outcome.as_ref().and_then(|o| o.as_ref().err()),
    })
}

/// # Safety
/// Voir `rarar_job_poll`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rarar_job_set_paused(job: *const RararJob, paused: u8) {
    // SAFETY: garanti par l'appelant.
    if let Some(job) = unsafe { job.as_ref() } {
        job.cancel.set_paused(paused != 0);
        // L'horloge suit l'état réel : une pause demandée après une annulation est ignorée.
        job.tracker.set_paused(job.cancel.is_paused());
    }
}

/// # Safety
/// Voir `rarar_job_poll`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rarar_job_cancel(job: *const RararJob) {
    // SAFETY: garanti par l'appelant.
    if let Some(job) = unsafe { job.as_ref() } {
        job.cancel.cancel();
    }
}

/// # Safety
/// `job` doit être nul ou venir de `rarar_job_start`, et n'être libéré qu'une fois, quand plus
/// aucun autre appel ne l'utilise.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rarar_job_free(job: *mut RararJob) {
    if job.is_null() {
        return;
    }
    // SAFETY: vient de `Box::into_raw` dans `rarar_job_start`.
    let mut job = unsafe { Box::from_raw(job) };
    job.cancel.cancel();
    if let Some(thread) = job.thread.take() {
        let _ = thread.join();
    }
}
