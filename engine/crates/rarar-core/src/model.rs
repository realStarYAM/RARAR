//! Types échangés avec les interfaces. Dérivé de RustyRAR (© Sujalx7, MIT).

use crate::extractor::ConflictPolicy;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveFormat {
    Zip,
    #[serde(rename = "7z")]
    SevenZ,
    Rar,
    Tar,
    TarGz,
    TarZst,
    Gz,
    Zst,
}

impl ArchiveFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Zip => "ZIP",
            Self::SevenZ => "7Z",
            Self::Rar => "RAR",
            Self::Tar => "TAR",
            Self::TarGz => "TAR.GZ",
            Self::TarZst => "TAR.ZST",
            Self::Gz => "GZ",
            Self::Zst => "ZST",
        }
    }

    /// Le format RAR est propriétaire : extraction seulement.
    pub fn supports_create(self) -> bool {
        self != Self::Rar
    }

    pub fn supports_encryption(self) -> bool {
        matches!(self, Self::Zip | Self::SevenZ)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionLevel {
    Store,
    Fast,
    #[default]
    Normal,
    Maximum,
}

impl CompressionLevel {
    pub fn deflate_level(self) -> u32 {
        match self {
            Self::Store => 0,
            Self::Fast => 1,
            Self::Normal => 6,
            Self::Maximum => 9,
        }
    }

    pub fn zstd_level(self) -> i32 {
        match self {
            Self::Store => 1,
            Self::Fast => 3,
            Self::Normal => 7,
            Self::Maximum => 19,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "path", rename_all = "snake_case")]
pub enum ExtractTarget {
    /// Directement dans le dossier de l'archive.
    Here,
    /// Dans un sous-dossier au nom de l'archive.
    ToFolder,
    /// Directement dans ce dossier.
    Custom(PathBuf),
    /// Un seul élément à la racine : posé tel quel. Plusieurs : rangés dans un dossier
    /// au nom de l'archive. Ne touche jamais à un élément déjà présent.
    Smart(PathBuf),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveEntry {
    /// Chemin normalisé dans l'archive, séparé par `/`.
    pub path: String,
    pub is_dir: bool,
    pub is_link: bool,
    /// Taille décompressée, `None` si le format ne l'annonce pas.
    pub size: Option<u64>,
    pub compressed_size: Option<u64>,
    /// Secondes depuis 1970, UTC.
    pub modified: Option<i64>,
    pub encrypted: bool,
    pub method: Option<String>,
    pub crc32: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveListing {
    pub archive_path: PathBuf,
    pub format: ArchiveFormat,
    pub format_label: String,
    pub archive_size: u64,
    pub total_uncompressed: Option<u64>,
    pub file_count: usize,
    pub folder_count: usize,
    pub has_encrypted_entries: bool,
    /// Archive solide : lire un fichier oblige à décoder ceux qui le précèdent.
    pub solid: bool,
    pub entries: Vec<ArchiveEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateOptions {
    pub inputs: Vec<PathBuf>,
    pub output_path: PathBuf,
    pub format: ArchiveFormat,
    #[serde(default)]
    pub level: CompressionLevel,
    #[serde(default)]
    pub password: Option<String>,
    /// 0 = tous les cœurs.
    #[serde(default)]
    pub threads: usize,
    /// Écarte `.DS_Store` et les autres fichiers de service.
    #[serde(default)]
    pub exclude_junk: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractOptions {
    pub archive_path: PathBuf,
    pub target: ExtractTarget,
    #[serde(default)]
    pub password: Option<String>,
    /// Fichiers ou dossiers à extraire. Vide : tout.
    #[serde(default)]
    pub selected_entries: Vec<String>,
    /// `selected_entries` désigne un seul fichier : s'arrêter dès qu'il est extrait.
    #[serde(default)]
    pub single_file: bool,
    #[serde(default)]
    pub conflict: ConflictPolicy,
    #[serde(default)]
    pub threads: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationSummary {
    /// Archive créée, ou élément à montrer après une extraction.
    pub output_path: PathBuf,
    pub format: ArchiveFormat,
    pub files_processed: u64,
    pub bytes_processed: u64,
    /// Taille de l'archive, pour une création.
    pub archive_size: Option<u64>,
    /// Éléments laissés de côté : conflit ignoré, lien dangereux, fichier spécial.
    pub skipped: u64,
    pub elapsed_ms: u64,
}

/// Aperçu en mémoire, borné. L'app macOS préfère Quick Look ; ceci sert aux autres interfaces.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PreviewContent {
    Text { text: String, language: String, truncated: bool, total_size: u64 },
    Image { mime: String, base64_data: String, size: u64 },
    Binary { size: u64, hex_head: String, message: String },
}
