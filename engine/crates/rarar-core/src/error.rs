use std::io;
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(io::Error),
    #[error("{path}: {source}")]
    File { path: PathBuf, source: io::Error },
    #[error("damaged archive: {0}")]
    Corrupt(String),
    #[error("unsupported archive: {0}")]
    Unsupported(String),
    #[error("unsafe path blocked for entry '{entry}': {reason}")]
    UnsafePath { entry: String, reason: String },
    #[error("a password is required")]
    PasswordRequired,
    #[error("wrong password")]
    InvalidPassword,
    #[error("entry not found: {0}")]
    EntryNotFound(String),
    #[error("destination already exists: {0}")]
    AlreadyExists(String),
    #[error("missing volume: {0}")]
    MissingVolume(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("cancelled")]
    Cancelled,
    #[error("{0}")]
    Other(String),
}

/// Marqueurs transportés à travers les bibliothèques qui ne parlent que `io::Error`.
///
/// `ErrorKind::Interrupted` ne convient pas : `io::copy` et `write_all` le traitent comme
/// « réessaie », et une annulation bouclerait sans fin.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Marker {
    #[error("cancelled")]
    Cancelled,
    /// L'aperçu a reçu assez de données.
    #[error("enough data")]
    Enough,
    /// Erreur d'écriture côté destination, à distinguer d'une archive abîmée.
    #[error("{0}")]
    Sink(Box<Error>),
}

impl Marker {
    pub(crate) fn io(self) -> io::Error {
        io::Error::other(self)
    }
}

impl Error {
    /// Identifiant stable, utilisé par les interfaces pour choisir un message traduit.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(e) => io_code(e),
            Self::File { source, .. } => io_code(source),
            Self::Corrupt(_) => "corrupt",
            Self::Unsupported(_) => "unsupported",
            Self::UnsafePath { .. } => "unsafe_path",
            Self::PasswordRequired => "password_required",
            Self::InvalidPassword => "invalid_password",
            Self::EntryNotFound(_) => "entry_not_found",
            Self::AlreadyExists(_) => "already_exists",
            Self::MissingVolume(_) => "missing_volume",
            Self::InvalidInput(_) => "invalid_input",
            Self::Cancelled => "cancelled",
            Self::Other(_) => "other",
        }
    }

    pub(crate) fn file(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
        move |source| match Error::from(source) {
            Error::Io(source) => Error::File { path: path.to_path_buf(), source },
            other => other,
        }
    }

    /// Une erreur de lecture pendant le décodage : l'archive est en cause, sauf si le
    /// système signale un vrai problème de fichier.
    pub(crate) fn decode(e: io::Error) -> Error {
        match Error::from(e) {
            Error::Io(e) if e.raw_os_error().is_none() => Error::Corrupt(e.to_string()),
            other => other,
        }
    }

    pub(crate) fn is_enough(&self) -> bool {
        matches!(self, Self::Io(e) if matches!(marker(e), Some(Marker::Enough)))
    }
}

fn marker(e: &io::Error) -> Option<&Marker> {
    let mut cur: Option<&(dyn std::error::Error + 'static)> =
        e.get_ref().map(|inner| inner as &(dyn std::error::Error + 'static));
    while let Some(err) = cur {
        if let Some(m) = err.downcast_ref::<Marker>() {
            return Some(m);
        }
        cur = match err.downcast_ref::<io::Error>() {
            Some(io) => io.get_ref().map(|i| i as &(dyn std::error::Error + 'static)),
            None => err.source(),
        };
    }
    None
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        match marker(&e) {
            Some(Marker::Cancelled) => Error::Cancelled,
            Some(Marker::Enough) => Error::Io(Marker::Enough.io()),
            Some(Marker::Sink(_)) => match e.into_inner().map(|b| b.downcast::<Marker>()) {
                Some(Ok(m)) => match *m {
                    Marker::Sink(err) => *err,
                    other => Error::Io(other.io()),
                },
                Some(Err(b)) => Error::Other(b.to_string()),
                None => Error::Other("write error".into()),
            },
            None => Error::Io(e),
        }
    }
}

fn io_code(e: &io::Error) -> &'static str {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => "disk_full",
        io::ErrorKind::PermissionDenied => "permission",
        io::ErrorKind::ReadOnlyFilesystem => "read_only",
        io::ErrorKind::NotFound => "not_found",
        // Windows : fichier ouvert ou verrouillé par un autre programme.
        _ if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) => "in_use",
        _ => "io",
    }
}
