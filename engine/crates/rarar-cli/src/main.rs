//! RARAR en ligne de commande. Dérivé de `rustyrar-cli` (RustyRAR, © Sujalx7, MIT).

use clap::{Args, Parser, Subcommand, ValueEnum};
use rarar_core::*;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "rarar",
    version,
    about = "RARAR : deux amis, une compression.",
    after_help = "Créé par Rodrigue & Adel. Licences et crédits : voir NOTICE.md."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Copy, Clone, ValueEnum)]
enum Format {
    Zip,
    #[value(name = "7z")]
    SevenZ,
    Tar,
    #[value(name = "tar-gz", alias = "tgz")]
    TarGz,
    #[value(name = "tar-zst", alias = "tzst")]
    TarZst,
    Gz,
    Zst,
}

impl From<Format> for ArchiveFormat {
    fn from(value: Format) -> Self {
        match value {
            Format::Zip => Self::Zip,
            Format::SevenZ => Self::SevenZ,
            Format::Tar => Self::Tar,
            Format::TarGz => Self::TarGz,
            Format::TarZst => Self::TarZst,
            Format::Gz => Self::Gz,
            Format::Zst => Self::Zst,
        }
    }
}

#[derive(Copy, Clone, ValueEnum)]
enum Level {
    Store,
    Fast,
    Normal,
    Maximum,
}

impl From<Level> for CompressionLevel {
    fn from(value: Level) -> Self {
        match value {
            Level::Store => Self::Store,
            Level::Fast => Self::Fast,
            Level::Normal => Self::Normal,
            Level::Maximum => Self::Maximum,
        }
    }
}

#[derive(Copy, Clone, ValueEnum)]
enum Conflict {
    KeepBoth,
    Overwrite,
    Skip,
    Fail,
}

impl From<Conflict> for ConflictPolicy {
    fn from(value: Conflict) -> Self {
        match value {
            Conflict::KeepBoth => Self::KeepBoth,
            Conflict::Overwrite => Self::Overwrite,
            Conflict::Skip => Self::Skip,
            Conflict::Fail => Self::Fail,
        }
    }
}

#[derive(Args)]
struct Common {
    /// Mot de passe. Préférer la variable RARAR_PASSWORD, invisible des autres programmes
    #[arg(short, long, env = "RARAR_PASSWORD", hide_env_values = true)]
    password: Option<String>,
    /// Nombre de threads, 0 pour tous les cœurs
    #[arg(short = 'j', long, default_value_t = 0)]
    threads: usize,
}

#[derive(Subcommand)]
enum Commands {
    /// Affiche le contenu d'une archive
    List {
        archive: PathBuf,
        #[command(flatten)]
        common: Common,
        #[arg(long)]
        json: bool,
    },
    /// Crée une archive (.zip, .7z, .tar, .tar.gz, .tar.zst, .gz, .zst)
    Create {
        output: PathBuf,
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Format, déduit du nom par défaut
        #[arg(short, long, value_enum)]
        format: Option<Format>,
        #[arg(short, long, value_enum, default_value_t = Level::Normal)]
        level: Level,
        /// Garde .DS_Store, Thumbs.db et les autres fichiers de service
        #[arg(long)]
        keep_junk: bool,
        #[command(flatten)]
        common: Common,
    },
    /// Extrait une archive (.rar, .zip, .7z, .tar, .tar.gz, .tar.zst, .gz, .zst)
    Extract {
        archive: PathBuf,
        /// Dossier de destination. Par défaut : un dossier au nom de l'archive, à côté d'elle
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Extrait directement à côté de l'archive
        #[arg(long, conflicts_with = "output")]
        here: bool,
        /// Fichier ou dossier à extraire (répétable)
        #[arg(long = "entry")]
        entries: Vec<String>,
        /// Que faire si un fichier existe déjà
        #[arg(long, value_enum, default_value_t = Conflict::KeepBoth)]
        conflict: Conflict,
        #[command(flatten)]
        common: Common,
    },
    /// Vérifie l'intégrité d'une archive
    Test {
        archive: PathBuf,
        #[command(flatten)]
        common: Common,
    },
    /// Montre un fichier de l'archive sans l'extraire
    Preview {
        archive: PathBuf,
        entry: String,
        #[command(flatten)]
        common: Common,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rarar : {}", explain(&e));
            ExitCode::FAILURE
        }
    }
}

fn explain(e: &Error) -> String {
    match e.code() {
        "password_required" => "mot de passe nécessaire".into(),
        "invalid_password" => "mot de passe incorrect".into(),
        "corrupt" => format!("archive endommagée ({e})"),
        "unsupported" => format!("format non pris en charge ({e})"),
        "missing_volume" => format!("il manque une partie de l'archive ({e})"),
        "unsafe_path" => format!("archive dangereuse, extraction refusée ({e})"),
        "disk_full" => "plus assez de place sur le disque".into(),
        _ => e.to_string(),
    }
}

fn run(cli: Cli) -> Result<()> {
    let cancel = CancelToken::new();
    match cli.command {
        Commands::List { archive, common, json } => {
            let l = list_archive(&archive, common.password.as_deref())?;
            if json {
                return print_json(&l);
            }
            let total = l.total_uncompressed.map_or("taille inconnue".into(), human_bytes);
            println!("{} : {}, {} fichiers, {} dossiers, {total}", archive.display(), l.format_label, l.file_count, l.folder_count);
            for e in l.entries {
                let size = if e.is_dir { "dossier".into() } else { e.size.map_or("?".into(), human_bytes) };
                let lock = if e.encrypted { "chiffré" } else { "" };
                println!("{size:>10}  {lock:<8}{}", e.path);
            }
        }
        Commands::Create { output, inputs, format, level, keep_junk, common } => {
            let format = match format {
                Some(f) => f.into(),
                None => detect_by_extension(&output)?,
            };
            let options = CreateOptions {
                inputs,
                output_path: output,
                format,
                level: level.into(),
                password: common.password,
                threads: common.threads,
                exclude_junk: !keep_junk,
            };
            report("Archive créée", create_archive(&options, &tracker("create"), &cancel))?;
        }
        Commands::Extract { archive, output, here, entries, conflict, common } => {
            let target = match output {
                Some(dir) => ExtractTarget::Custom(dir),
                None if here => ExtractTarget::Here,
                None => ExtractTarget::ToFolder,
            };
            let options = ExtractOptions {
                archive_path: archive,
                target,
                password: common.password,
                selected_entries: entries,
                single_file: false,
                conflict: conflict.into(),
                threads: common.threads,
            };
            report("Archive extraite", extract_archive(&options, &tracker("extract"), &cancel))?;
        }
        Commands::Test { archive, common } => {
            let password = common.password.as_deref();
            let result = test_archive(&archive, password, common.threads, &tracker("test"), &cancel);
            report("Archive intacte", result)?;
        }
        Commands::Preview { archive, entry, common, json } => {
            let content = preview_entry(&archive, &entry, common.password.as_deref())?;
            if json {
                return print_json(&content);
            }
            match content {
                PreviewContent::Text { text, .. } => println!("{text}"),
                PreviewContent::Image { mime, size, .. } => println!("Image {mime}, {}", human_bytes(size)),
                PreviewContent::Binary { size, hex_head, .. } => {
                    println!("Fichier binaire, {}\n{hex_head}", human_bytes(size));
                }
            }
        }
    }
    Ok(())
}

fn print_json(value: &impl serde::Serialize) -> Result<()> {
    let json = serde_json::to_string_pretty(value).map_err(|e| Error::Other(e.to_string()))?;
    println!("{json}");
    Ok(())
}

fn tracker(operation: &str) -> ProgressTracker {
    if !io::stderr().is_terminal() {
        return ProgressTracker::silent(operation);
    }
    ProgressTracker::new(operation, |p| {
        let percent = p.percent.map_or("…".into(), |v| format!("{v:.0} %"));
        let left = p.eta_ms.map_or(String::new(), |ms| format!(", reste {} s", ms.div_ceil(1000)));
        eprint!("\r\x1b[K{percent}  {}/s{left}  {}", human_bytes(p.speed as u64), p.current_file);
        let _ = io::stderr().flush();
    })
}

fn report(done: &str, result: Result<OperationSummary>) -> Result<()> {
    if io::stderr().is_terminal() {
        eprint!("\r\x1b[K");
    }
    let s = result?;
    let speed = s.bytes_processed as f64 / (s.elapsed_ms.max(1) as f64 / 1000.0);
    println!(
        "{done} : {}\n{} fichiers, {} en {:.2} s ({}/s)",
        s.output_path.display(),
        s.files_processed,
        human_bytes(s.bytes_processed),
        s.elapsed_ms as f64 / 1000.0,
        human_bytes(speed as u64)
    );
    if s.skipped > 0 {
        println!("{} éléments laissés de côté", s.skipped);
    }
    Ok(())
}

/// Unités décimales, comme dans le Finder.
fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["o", "Ko", "Mo", "Go", "To"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 999.5 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let digits = usize::from(unit > 0 && value < 99.95);
    format!("{value:.digits$} {}", UNITS[unit]).replace('.', ",")
}
