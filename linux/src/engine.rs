//! Le moteur, vu de l'interface : travaux en arrière-plan et erreurs en français.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gtk::gio;
use rarar_core::{
    ArchiveListing, CancelToken, CreateOptions, Error, ExtractOptions, OperationSummary, PreviewContent, ProgressEvent,
    ProgressTracker,
};

/// Une erreur du moteur. `detail` : précision technique, en anglais.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub code: &'static str,
    pub detail: String,
}

impl From<Error> for Failure {
    fn from(e: Error) -> Self {
        Self { code: e.code(), detail: e.to_string() }
    }
}

impl Failure {
    pub fn internal() -> Self {
        Self { code: "other", detail: "internal error".into() }
    }

    /// Le moteur a laissé l'élément de côté, ou c'est un lien dont la cible n'est pas avec lui.
    pub fn not_extracted() -> Self {
        Self { code: "not_extracted", detail: "the entry was skipped, or is a link".into() }
    }

    pub fn needs_password(&self) -> bool {
        matches!(self.code, "password_required" | "invalid_password")
    }

    pub fn description(&self) -> String {
        match self.code {
            "password_required" => "Cette archive est protégée par un mot de passe.",
            "invalid_password" => "Le mot de passe est incorrect.",
            "corrupt" => "L’archive est endommagée ou incomplète.",
            "unsupported" => "Ce format d’archive n’est pas pris en charge.",
            "unsafe_path" => "Cette archive essaie d’écrire en dehors du dossier choisi. Rien n’a été extrait.",
            "missing_volume" => {
                let volume = self.detail.split_once(": ").map_or(self.detail.as_str(), |(_, v)| v);
                let name = Path::new(volume).file_name().unwrap_or_default().to_string_lossy();
                return format!("Il manque une partie de l’archive : {name}.");
            }
            "disk_full" => "Il n’y a plus assez de place sur le disque.",
            "permission" => "Vous n’avez pas le droit de lire ou d’écrire à cet endroit.",
            "read_only" => "Ce disque est en lecture seule. Choisir un autre dossier de destination.",
            "not_found" => "Ce fichier est introuvable. Il a peut-être été déplacé ou supprimé.",
            "already_exists" => "Un élément du même nom existe déjà.",
            "not_extracted" => "C’est un raccourci vers un autre élément (un lien symbolique). Ouvrir directement cet élément dans l’archive.",
            "io" => "Une erreur de lecture ou d’écriture est survenue.",
            _ => "Une erreur inattendue est survenue.",
        }
        .into()
    }
}

/// Fait travailler le moteur hors du fil de l'interface.
async fn background<T: Send + 'static>(work: impl FnOnce() -> rarar_core::Result<T> + Send + 'static) -> Result<T, Failure> {
    gio::spawn_blocking(work).await.map_err(|_| Failure::internal())?.map_err(Failure::from)
}

pub async fn list(path: PathBuf, password: Option<String>) -> Result<ArchiveListing, Failure> {
    background(move || rarar_core::list_archive(&path, password.as_deref())).await
}

pub async fn preview(path: PathBuf, entry: String, password: Option<String>) -> Result<PreviewContent, Failure> {
    background(move || rarar_core::preview_entry(&path, &entry, password.as_deref())).await
}

#[derive(Debug, Clone)]
pub enum Request {
    Create(CreateOptions),
    Extract(ExtractOptions),
    Test { archive: PathBuf, password: Option<String> },
}

type Outcome = Result<OperationSummary, Failure>;

/// Un travail en cours. L'abandonner l'annule.
pub struct Job {
    tracker: Arc<ProgressTracker>,
    cancel: CancelToken,
    outcome: Arc<Mutex<Option<Outcome>>>,
}

impl Job {
    pub fn start(request: Request) -> Self {
        let tracker = Arc::new(ProgressTracker::silent("rarar"));
        let cancel = CancelToken::new();
        let outcome = Arc::new(Mutex::new(None));
        let job = Self { tracker: tracker.clone(), cancel: cancel.clone(), outcome: outcome.clone() };
        let store = move |result: Outcome| *outcome.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
        let failed = store.clone();
        let started = std::thread::Builder::new().name("rarar-job".into()).spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| match &request {
                Request::Create(o) => rarar_core::create_archive(o, &tracker, &cancel),
                Request::Extract(o) => rarar_core::extract_archive(o, &tracker, &cancel),
                Request::Test { archive, password } => {
                    rarar_core::test_archive(archive, password.as_deref(), 0, &tracker, &cancel)
                }
            }));
            store(result.map_or_else(|_| Err(Failure::internal()), |r| r.map_err(Failure::from)));
        });
        if started.is_err() {
            failed(Err(Failure::internal()));
        }
        job
    }

    pub fn progress(&self) -> ProgressEvent {
        self.tracker.snapshot()
    }

    /// Le résultat, une fois le travail fini.
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_paused(&self, paused: bool) {
        self.cancel.set_paused(paused);
        self.tracker.set_paused(paused);
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Exécute un petit travail sans le montrer.
pub fn run_blocking(request: Request) -> Outcome {
    let (tracker, cancel) = (ProgressTracker::silent("rarar"), CancelToken::new());
    match &request {
        Request::Create(o) => rarar_core::create_archive(o, &tracker, &cancel),
        Request::Extract(o) => rarar_core::extract_archive(o, &tracker, &cancel),
        Request::Test { archive, password } => rarar_core::test_archive(archive, password.as_deref(), 0, &tracker, &cancel),
    }
    .map_err(Failure::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rarar_core::{ArchiveFormat, CompressionLevel};
    use std::time::Duration;

    #[test]
    fn errors_are_translated() {
        for code in ["corrupt", "invalid_password", "permission", "not_extracted", "inconnu"] {
            let text = Failure { code, detail: "english text".into() }.description();
            assert!(!text.contains("english"), "{code}");
        }
        let volume = Failure { code: "missing_volume", detail: "missing volume: /a/b/film.part2.rar".into() };
        assert_eq!(volume.description(), "Il manque une partie de l’archive : film.part2.rar.");
    }

    #[test]
    fn pause_and_cancel_leave_nothing() {
        let t = tempfile::TempDir::new().unwrap();
        let big = t.path().join("gros.bin");
        // Peu compressible, sans dépendre d'un générateur aléatoire.
        let mut x = 0x9E37_79B9_7F4A_7C15_u64;
        let bytes: Vec<u8> = (0..12 << 20)
            .flat_map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x.to_le_bytes()
            })
            .collect();
        std::fs::write(&big, bytes).unwrap();
        let output = t.path().join("sortie");
        std::fs::create_dir(&output).unwrap();
        let job = Job::start(Request::Create(CreateOptions {
            inputs: vec![big],
            output_path: output.join("a.7z"),
            format: ArchiveFormat::SevenZ,
            level: CompressionLevel::Maximum,
            password: None,
            threads: 0,
            exclude_junk: true,
        }));
        job.set_paused(true);
        std::thread::sleep(Duration::from_millis(300));
        let before = job.progress().bytes_done;
        std::thread::sleep(Duration::from_millis(300));
        assert!(job.outcome().is_none() && job.progress().paused);
        assert_eq!(before, job.progress().bytes_done);
        job.cancel();
        let outcome = loop {
            if let Some(o) = job.outcome() {
                break o;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(outcome.unwrap_err().code, "cancelled");
        assert_eq!(std::fs::read_dir(&output).unwrap().count(), 0);
    }
}
