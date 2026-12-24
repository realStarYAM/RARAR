//! Moteur d'archives de RARAR.
//!
//! Dérivé de `rustyrar-core` (RustyRAR, © Sujalx7, licence MIT) :
//! <https://github.com/Sujalx77/Rustyrar>. Voir `NOTICE.md` pour la liste des changements.

pub mod detect;
pub mod error;
pub mod extractor;
pub mod formats;
pub mod model;
pub mod ops;
pub mod platform;
pub mod preview;
pub mod progress;
pub mod security;
pub mod themes;

pub use detect::{archive_folder_stem, detect_by_extension, detect_format};
pub use error::{Error, Result};
pub use extractor::ConflictPolicy;
pub use model::*;
pub use ops::{create_archive, extract_archive, list_archive, preview_entry, test_archive};
pub use progress::{CancelToken, ProgressEvent, ProgressTracker};
