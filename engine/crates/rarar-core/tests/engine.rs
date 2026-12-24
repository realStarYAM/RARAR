//! Tests de bout en bout du moteur. Les six premiers viennent de RustyRAR (© Sujalx7, MIT).

use rarar_core::*;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use unicode_normalization::UnicodeNormalization;

const CREATABLE: [(ArchiveFormat, &str); 4] = [
    (ArchiveFormat::Zip, "zip"),
    (ArchiveFormat::SevenZ, "7z"),
    (ArchiveFormat::TarGz, "tar.gz"),
    (ArchiveFormat::TarZst, "tar.zst"),
];

fn create(inputs: &[PathBuf], out: &Path, format: ArchiveFormat, password: Option<&str>) -> Result<OperationSummary> {
    create_level(inputs, out, format, password, CompressionLevel::Fast)
}

fn create_level(
    inputs: &[PathBuf],
    out: &Path,
    format: ArchiveFormat,
    password: Option<&str>,
    level: CompressionLevel,
) -> Result<OperationSummary> {
    let o = CreateOptions {
        inputs: inputs.to_vec(),
        output_path: out.to_path_buf(),
        format,
        level,
        password: password.map(str::to_owned),
        threads: 0,
        exclude_junk: true,
    };
    create_archive(&o, &ProgressTracker::silent("create"), &CancelToken::new())
}

fn options(archive: &Path, target: ExtractTarget, password: Option<&str>) -> ExtractOptions {
    ExtractOptions {
        archive_path: archive.to_path_buf(),
        target,
        password: password.map(str::to_owned),
        selected_entries: vec![],
        single_file: false,
        conflict: ConflictPolicy::KeepBoth,
        threads: 0,
    }
}

fn run(o: &ExtractOptions) -> Result<OperationSummary> {
    extract_archive(o, &ProgressTracker::silent("extract"), &CancelToken::new())
}

fn extract(archive: &Path, dest: &Path, password: Option<&str>) -> Result<OperationSummary> {
    run(&options(archive, ExtractTarget::Custom(dest.to_path_buf()), password))
}

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

/// Octets pseudo-aléatoires reproductibles ; `mix` règle à quel point ils se compressent.
fn noise(len: usize, mix: u64) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let mut v = Vec::with_capacity(len + 8);
    while v.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        if x % 8 < mix { v.extend(x.to_le_bytes()) } else { v.extend(b"RARAR : ") }
    }
    v.truncate(len);
    v
}

fn sample_tree(root: &Path) -> Vec<PathBuf> {
    let p = root.join("projet");
    fs::create_dir_all(p.join("src/profond/encore")).unwrap();
    fs::create_dir_all(p.join("dossier vide")).unwrap();
    fs::write(p.join("src/main.rs"), "fn main() {\n    println!(\"bonjour\");\n}\n").unwrap();
    fs::write(p.join("src/profond/encore/été à Noël ❤️.txt"), "accents").unwrap();
    fs::write(p.join("vide.txt"), "").unwrap();
    fs::write(p.join(".DS_Store"), "à exclure").unwrap();
    fs::write(p.join("log.txt"), "ligne de journal répétée\n".repeat(5000)).unwrap();
    fs::write(p.join("gros.bin"), noise(5 * 1024 * 1024 + 123, 3)).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        fs::write(p.join("outil"), "#!/bin/sh\necho ok\n").unwrap();
        fs::set_permissions(p.join("outil"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(p.join("lecture seule"), "x").unwrap();
        fs::set_permissions(p.join("lecture seule"), fs::Permissions::from_mode(0o444)).unwrap();
        symlink("src/main.rs", p.join("lien")).unwrap();
        symlink("src", p.join("lien-dossier")).unwrap();
    }
    let old = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::set_times(p.join("log.txt"), fs::FileTimes::new().set_modified(old)).unwrap();
    vec![p]
}

/// Compare deux arborescences : noms, contenus, permissions, liens et dates.
fn assert_same_tree(a: &Path, b: &Path) {
    fn names(p: &Path) -> Vec<String> {
        let mut v: Vec<_> = fs::read_dir(p)
            .unwrap()
            // `bsdtar` décompose les accents ; pour APFS c'est le même nom.
            .map(|e| e.unwrap().file_name().into_string().unwrap().nfc().collect::<String>())
            .filter(|n| n != ".DS_Store")
            .collect();
        v.sort();
        v
    }
    assert_eq!(names(a), names(b), "contenu de {}", b.display());
    for n in names(a) {
        let (x, y) = (a.join(&n), b.join(&n));
        let (mx, my) = (fs::symlink_metadata(&x).unwrap(), fs::symlink_metadata(&y).unwrap());
        assert_eq!(mx.file_type(), my.file_type(), "{n}");
        if mx.is_symlink() {
            assert_eq!(fs::read_link(&x).unwrap(), fs::read_link(&y).unwrap(), "{n}");
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(mx.permissions().mode(), my.permissions().mode(), "permissions de {n}");
        }
        let secs = |m: &fs::Metadata| {
            m.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
        };
        assert_eq!(secs(&mx), secs(&my), "date de {n}");
        if mx.is_dir() {
            assert_same_tree(&x, &y);
        } else {
            assert!(fs::read(&x).unwrap() == fs::read(&y).unwrap(), "contenu de {n}");
        }
    }
}

/// Sous Windows, créer un lien symbolique demande le mode développeur ou un administrateur.
/// Sans ce droit, RARAR laisse les liens de côté et le dit dans son résumé.
fn links_allowed() -> bool {
    #[cfg(windows)]
    {
        let t = TempDir::new().unwrap();
        std::os::windows::fs::symlink_file("x", t.path().join("lien")).is_ok()
    }
    #[cfg(not(windows))]
    true
}

/// Rien d'autre que les noms attendus : ni fichier provisoire, ni reste.
fn assert_only(dir: &Path, expected: &[&str]) {
    let mut found: Vec<_> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    found.sort();
    let mut expected = expected.to_vec();
    expected.sort();
    assert_eq!(found, expected);
}

// ---------------------------------------------------------------- Aller-retour

#[test]
fn roundtrip_every_format_and_level() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    std::thread::scope(|s| {
        for (format, ext) in CREATABLE.into_iter().chain([(ArchiveFormat::Tar, "tar")]) {
            for level in [CompressionLevel::Store, CompressionLevel::Fast, CompressionLevel::Normal, CompressionLevel::Maximum] {
                let (inputs, t) = (&inputs, t.path());
                s.spawn(move || {
                    let name = format!("{level:?}.{ext}");
                    let archive = t.join(&name);
                    let made = create_level(inputs, &archive, format, None, level).unwrap();
                    let files = if cfg!(unix) { 9 } else { 5 };
                    assert_eq!(made.files_processed, files, "{name}");
                    assert_eq!(made.archive_size, Some(fs::metadata(&archive).unwrap().len()));

                    let listing = list_archive(&archive, None).unwrap();
                    assert_eq!(listing.format, format);
                    assert_eq!(listing.file_count as u64, files, "{name}");
                    assert!(listing.total_uncompressed.is_some());
                    assert!(listing.entries.iter().all(|e| !e.path.contains(".DS_Store")));
                    assert!(!listing.has_encrypted_entries);

                    let out = t.join(format!("sortie {name}"));
                    let done = extract(&archive, &out, None).unwrap();
                    assert_eq!(done.files_processed, files - if format == ArchiveFormat::Tar || ext.starts_with("tar") { 2 * u64::from(cfg!(unix)) } else { 0 }, "{name}");
                    assert_eq!(done.skipped, 0);
                    assert_same_tree(&inputs[0], &out.join("projet"));
                    test_archive(&archive, None, 0, &ProgressTracker::silent("test"), &CancelToken::new()).unwrap();
                });
            }
        }
    });
}

#[test]
fn encrypted_roundtrip_and_wrong_passwords() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    for (format, ext) in [(ArchiveFormat::Zip, "zip"), (ArchiveFormat::SevenZ, "7z")] {
        let archive = t.path().join(format!("secret.{ext}"));
        create(&inputs, &archive, format, Some("Clé secrète ❤️")).unwrap();
        let out = t.path().join(format!("ok-{ext}"));
        extract(&archive, &out, Some("Clé secrète ❤️")).unwrap();
        assert_same_tree(&inputs[0], &out.join("projet"));

        let bad = t.path().join("bad");
        assert!(matches!(extract(&archive, &bad, Some("faux")), Err(Error::InvalidPassword)), "{ext}");
        assert!(matches!(extract(&archive, &bad, None), Err(Error::PasswordRequired)), "{ext}");
        assert!(!bad.exists(), "un échec ne doit rien laisser");
        // Le contenu ne doit apparaître nulle part en clair.
        let raw = fs::read(&archive).unwrap();
        assert!(!raw.windows(7).any(|w| w == b"bonjour"));
    }
    // Le ZIP montre les noms ; le 7z les cache aussi.
    let zip = list_archive(&t.path().join("secret.zip"), None).unwrap();
    assert!(zip.has_encrypted_entries);
    let sz = t.path().join("secret.7z");
    assert!(matches!(list_archive(&sz, None), Err(Error::PasswordRequired)));
    assert!(matches!(list_archive(&sz, Some("faux")), Err(Error::InvalidPassword)));
    assert!(list_archive(&sz, Some("Clé secrète ❤️")).unwrap().has_encrypted_entries);
    assert!(create(&inputs, &t.path().join("x.tar.gz"), ArchiveFormat::TarGz, Some("x")).is_err());
}

#[test]
fn large_files_split_across_cores() {
    let t = TempDir::new().unwrap();
    // Juste au-dessus d'un bloc 7z, et des tailles autour des frontières de blocs ZIP.
    let big = t.path().join("big.bin");
    fs::write(&big, noise(40 << 20, 1)).unwrap();
    let mut inputs = vec![big];
    for (i, len) in [1 << 20, (1 << 20) + 1, 2 << 20, (3 << 20) - 1, 32768, 1].into_iter().enumerate() {
        let p = t.path().join(format!("bord{i}.bin"));
        fs::write(&p, noise(len, 8)).unwrap();
        inputs.push(p);
    }
    std::thread::scope(|s| {
        for (format, ext) in [(ArchiveFormat::Zip, "zip"), (ArchiveFormat::SevenZ, "7z")] {
            for password in [None, Some("mot de passe")] {
                let (t, inputs) = (t.path(), &inputs);
                s.spawn(move || {
                    let id = format!("{ext}{}", password.is_some());
                    let archive = t.join(format!("{id}.{ext}"));
                    create(inputs, &archive, format, password).unwrap();
                    let out = t.join(id);
                    extract(&archive, &out, password).unwrap();
                    for i in inputs {
                        let o = out.join(i.file_name().unwrap());
                        assert!(fs::read(i).unwrap() == fs::read(&o).unwrap(), "{}", o.display());
                    }
                });
            }
        }
    });
}

#[test]
fn single_streams_and_multi_member_gzip() {
    let t = TempDir::new().unwrap();
    let src = t.path().join("note.txt");
    fs::write(&src, "contenu simple ".repeat(400)).unwrap();
    for (format, ext) in [(ArchiveFormat::Gz, "gz"), (ArchiveFormat::Zst, "zst")] {
        let archive = t.path().join(format!("note.txt.{ext}"));
        create(std::slice::from_ref(&src), &archive, format, None).unwrap();
        let listing = list_archive(&archive, None).unwrap();
        assert_eq!(listing.entries[0].path, "note.txt");
        assert_eq!(listing.entries[0].size, Some(6000), "{ext}");
        let out = t.path().join(ext);
        extract(&archive, &out, None).unwrap();
        assert_eq!(fs::read(out.join("note.txt")).unwrap(), fs::read(&src).unwrap());
    }
    // `cat a.gz b.gz` est un GZ valide ; RustyRAR n'en lisait que la première partie.
    let gz = fs::read(t.path().join("note.txt.gz")).unwrap();
    fs::write(t.path().join("double.gz"), [gz.clone(), gz].concat()).unwrap();
    let out = t.path().join("double");
    extract(&t.path().join("double.gz"), &out, None).unwrap();
    assert_eq!(fs::metadata(out.join("double")).unwrap().len(), 12000);
}

#[test]
fn a_real_dot_underscore_file_survives_in_a_tar() {
    let t = TempDir::new().unwrap();
    let archive = t.path().join("a.tar");
    let mut b = tar::Builder::new(fs::File::create(&archive).unwrap());
    for (name, data) in [("._vrai", &b"du texte"[..]), ("._court", b"x"), ("._attributs", b"\x00\x05\x16\x07...")] {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o644);
        b.append_data(&mut h, name, data).unwrap();
    }
    b.finish().unwrap();
    assert_eq!(list_archive(&archive, None).unwrap().file_count, 2);
    let out = t.path().join("out");
    extract(&archive, &out, None).unwrap();
    assert_only(&out, &["._court", "._vrai"]);
    assert_eq!(fs::read_to_string(out.join("._vrai")).unwrap(), "du texte");
}

#[test]
fn same_names_from_different_folders_are_both_kept() {
    let t = TempDir::new().unwrap();
    for d in ["a", "b"] {
        fs::create_dir(t.path().join(d)).unwrap();
        fs::write(t.path().join(d).join("photo.jpg"), d).unwrap();
    }
    let archive = t.path().join("x.zip");
    create(&[t.path().join("a/photo.jpg"), t.path().join("b/photo.jpg")], &archive, ArchiveFormat::Zip, None).unwrap();
    let names: Vec<_> = list_archive(&archive, None).unwrap().entries.into_iter().map(|e| e.path).collect();
    assert_eq!(names, ["photo.jpg", "photo 2.jpg"]);
}

#[test]
fn archive_inside_its_own_source_folder() {
    let t = TempDir::new().unwrap();
    fs::write(t.path().join("a.txt"), "a").unwrap();
    let archive = t.path().join("moi.zip");
    fs::write(&archive, "ancienne version").unwrap();
    let made = create(&[t.path().to_path_buf()], &archive, ArchiveFormat::Zip, None).unwrap().output_path;
    // Un fichier du même nom existait : il reste intact, il est archivé avec le reste, et la
    // nouvelle archive est numérotée. Elle ne se contient pas elle-même.
    assert_eq!(made, t.path().join("moi 2.zip"));
    assert_eq!(fs::read_to_string(&archive).unwrap(), "ancienne version");
    let mut names: Vec<_> = list_archive(&made, None)
        .unwrap()
        .entries
        .into_iter()
        .filter(|e| !e.is_dir)
        .map(|e| e.path.rsplit('/').next().unwrap().to_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["a.txt", "moi.zip"]);
}

// ---------------------------------------------------------------- RAR

#[test]
fn rar_fixtures() {
    let t = TempDir::new().unwrap();
    let l = list_archive(&data("version.rar"), None).unwrap();
    assert_eq!((l.format, l.entries[0].path.as_str()), (ArchiveFormat::Rar, "VERSION"));
    extract(&data("version.rar"), t.path(), None).unwrap();
    assert_eq!(fs::read_to_string(t.path().join("VERSION")).unwrap(), "unrar-0.4.0");

    let l = list_archive(&data("unicode.rar"), None).unwrap();
    assert_eq!(l.entries[0].path, "te…―st✌");
    // Le nom de l'archive elle-même contient un emoji.
    list_archive(&data("unicodefilename❤️.rar"), None).unwrap();
    list_archive(&data("solid.rar"), None).unwrap();
}

#[test]
fn rar_passwords() {
    let t = TempDir::new().unwrap();
    let crypted = data("crypted.rar");
    assert!(list_archive(&crypted, None).unwrap().has_encrypted_entries);
    assert!(matches!(extract(&crypted, t.path(), None), Err(Error::PasswordRequired)));
    assert!(matches!(extract(&crypted, t.path(), Some("faux")), Err(Error::InvalidPassword)));
    assert_only(t.path(), &[]);
    extract(&crypted, t.path(), Some("unrar")).unwrap();
    assert!(fs::read_to_string(t.path().join(".gitignore")).unwrap().starts_with("target"));

    // En-têtes chiffrés : même les noms demandent le mot de passe.
    let hidden = data("comment-hpw-password.rar");
    assert!(matches!(list_archive(&hidden, None), Err(Error::PasswordRequired)));
    assert!(matches!(list_archive(&hidden, Some("faux")), Err(Error::InvalidPassword)));
    assert_eq!(list_archive(&hidden, Some("password")).unwrap().entries[0].path, ".gitignore");
}

#[test]
fn rar_missing_volumes_are_reported() {
    let t = TempDir::new().unwrap();
    let e = extract(&data("archive.part1.rar"), t.path(), None).unwrap_err();
    assert!(matches!(e, Error::MissingVolume(_)), "{e:?}");
    let e = list_archive(&data("100M.part00002.rar"), None).unwrap_err();
    assert!(matches!(&e, Error::MissingVolume(v) if v.contains("100M.part00001")), "{e:?}");
}

/// Les dates se trouvent après le décalage de structure d'`unrar_sys` (voir `rar_sys.rs`).
#[test]
fn rar_dates_are_right() {
    let l = list_archive(&data("version.rar"), None).unwrap();
    let year = 1970 + l.entries[0].modified.unwrap() / 31_556_952;
    assert!((2014..=2020).contains(&year), "{year}");
}

enum RarItem<'a> {
    File(&'a [u8]),
    Link(&'a str),
    Dir,
}

/// Fabrique un RAR5 non compressé d'après la documentation publique du conteneur, pour essayer
/// de gros fichiers et des liens. Aucun algorithme de compression RAR n'intervient.
fn stored_rar(path: &Path, items: &[(&str, RarItem<'_>)]) {
    fn vint(mut n: u64) -> Vec<u8> {
        let mut v = Vec::new();
        while n >= 0x80 {
            v.push(n as u8 | 0x80);
            n >>= 7;
        }
        v.push(n as u8);
        v
    }
    fn header(out: &mut impl Write, body: Vec<u8>) {
        let sized = [vint(body.len() as u64), body].concat();
        out.write_all(&crc32fast::hash(&sized).to_le_bytes()).unwrap();
        out.write_all(&sized).unwrap();
    }
    let mut out = std::io::BufWriter::new(fs::File::create(path).unwrap());
    out.write_all(b"Rar!\x1a\x07\x01\x00").unwrap();
    header(&mut out, vec![1, 0, 0]);
    for (name, item) in items {
        let (content, mode, extra, flags): (&[u8], u64, Vec<u8>, u64) = match item {
            RarItem::File(d) => (d, 0o100640, vec![], 4),
            RarItem::Dir => (&[], 0o040755, vec![], 1),
            RarItem::Link(target) => {
                let record = [vec![5, 1, 0], vint(target.len() as u64), target.as_bytes().to_vec()].concat();
                (&[], 0o120777, [vint(record.len() as u64), record].concat(), 4)
            }
        };
        let mut b = vec![2, 2 | u8::from(!extra.is_empty())];
        if !extra.is_empty() {
            b.extend(vint(extra.len() as u64));
        }
        b.extend(vint(content.len() as u64));
        b.extend(vint(flags));
        b.extend(vint(content.len() as u64));
        b.extend(vint(mode));
        if flags & 4 != 0 {
            b.extend(crc32fast::hash(content).to_le_bytes());
        }
        b.extend([0, 1]);
        b.extend(vint(name.len() as u64));
        b.extend(name.as_bytes());
        b.extend(extra);
        header(&mut out, b);
        out.write_all(content).unwrap();
    }
    header(&mut out, vec![5, 0, 0]);
}

/// RAR 4 contenant un lien : sa cible est le contenu de l'entrée, pas un champ d'en-tête.
#[test]
fn rar4_links() {
    fn block(kind: u8, flags: u16, body: &[u8]) -> Vec<u8> {
        let mut b = vec![kind];
        b.extend(flags.to_le_bytes());
        b.extend((body.len() as u16 + 7).to_le_bytes());
        b.extend(body);
        [(crc32fast::hash(&b) as u16).to_le_bytes().to_vec(), b].concat()
    }
    let t = TempDir::new().unwrap();
    let mut rar = b"Rar!\x1a\x07\x00".to_vec();
    rar.extend(block(0x73, 0, &[0; 6]));
    for (name, data, mode) in [("cible.txt", "contenu", 0o100644u32), ("lien", "cible.txt", 0o120777)] {
        let len = (data.len() as u32).to_le_bytes();
        let mut h = [len, len].concat();
        h.push(3);
        h.extend(crc32fast::hash(data.as_bytes()).to_le_bytes());
        h.extend(0x5B21_6000u32.to_le_bytes());
        h.extend([29, 0x30]);
        h.extend((name.len() as u16).to_le_bytes());
        h.extend(mode.to_le_bytes());
        h.extend(name.as_bytes());
        rar.extend(block(0x74, 0x8000, &h));
        rar.extend(data.as_bytes());
    }
    rar.extend(block(0x7b, 0x4000, &[]));
    let archive = t.path().join("a.rar");
    fs::write(&archive, rar).unwrap();
    assert!(list_archive(&archive, None).unwrap().entries[1].is_link);
    let out = t.path().join("out");
    let done = extract(&archive, &out, None).unwrap();
    assert_eq!(fs::read_to_string(out.join("cible.txt")).unwrap(), "contenu");
    // UnRAR ne sait pas lire la cible d'un lien RAR 4 sous Windows, quels que soient les droits.
    if cfg!(windows) {
        assert_eq!(done.skipped, 1);
        return assert_only(&out, &["cible.txt"]);
    }
    assert_eq!(done.skipped, 0);
    assert_eq!(fs::read_link(out.join("lien")).unwrap(), Path::new("cible.txt"));
    assert_eq!(fs::read_to_string(out.join("lien")).unwrap(), "contenu");
}

#[test]
fn rar_streams_large_files_links_and_modes() {
    let t = TempDir::new().unwrap();
    let archive = t.path().join("gros.rar");
    let big = noise(30 << 20, 8);
    stored_rar(&archive, &[
        ("d", RarItem::Dir),
        ("d/big.bin", RarItem::File(&big)),
        ("d/lien", RarItem::Link("big.bin")),
        ("évasion", RarItem::Link("../../etc/passwd")),
        ("petit.txt", RarItem::File(b"fin")),
    ]);
    let out = t.path().join("out");
    let done = extract(&archive, &out, None).unwrap();
    assert!(fs::read(out.join("d/big.bin")).unwrap() == big);
    assert_eq!(fs::read_to_string(out.join("petit.txt")).unwrap(), "fin");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(out.join("petit.txt")).unwrap().permissions().mode() & 0o777, 0o640);
        assert_eq!(fs::read_link(out.join("d/lien")).unwrap(), Path::new("big.bin"));
        assert_eq!(done.skipped, 1);
    }
    assert!(out.join("évasion").symlink_metadata().is_err());
    // Windows écarte aussi l'autre lien si le compte n'a pas le droit d'en créer.
    assert!((1..=2).contains(&done.skipped));
}

#[test]
fn rar_can_be_read_by_several_threads_at_once() {
    let t = TempDir::new().unwrap();
    std::thread::scope(|s| {
        for i in 0..12 {
            let out = t.path().join(i.to_string());
            s.spawn(move || {
                for n in 0..25 {
                    let out = out.join(n.to_string());
                    extract(&data("crypted.rar"), &out, Some("unrar")).unwrap();
                    assert!(matches!(list_archive(&data("comment-hpw-password.rar"), Some("x")), Err(Error::InvalidPassword)));
                    extract(&data("version.rar"), &out, None).unwrap();
                }
            });
        }
    });
}

// ---------------------------------------------------------------- Pause, annulation, progression

type Job = Box<dyn FnOnce(&ProgressTracker, &CancelToken) -> Result<OperationSummary> + Send>;

/// Toutes les opérations longues, sur de vrais volumes : (nom, dossier qui doit rester propre, travail).
fn long_jobs(t: &Path, size: usize) -> Vec<(String, PathBuf, Job)> {
    let src = t.join("source.bin");
    let content = noise(size, 6);
    fs::write(&src, &content).unwrap();
    let mut jobs: Vec<(String, PathBuf, Job)> = Vec::new();
    std::thread::scope(|s| {
        for (format, ext) in CREATABLE {
            let src = src.clone();
            s.spawn(move || create(&[src], &t.join(format!("prêt.{ext}")), format, None).unwrap());
        }
        s.spawn(|| stored_rar(&t.join("prêt.rar"), &[("source.bin", RarItem::File(&content))]));
    });
    for (format, ext) in CREATABLE {
        let dir = t.join(format!("création {ext}"));
        fs::create_dir(&dir).unwrap();
        let o = CreateOptions {
            inputs: vec![src.clone()],
            output_path: dir.join(format!("a.{ext}")),
            format,
            level: CompressionLevel::Normal,
            password: None,
            threads: 2,
            exclude_junk: true,
        };
        jobs.push((format!("créer {ext}"), dir, Box::new(move |p, c| create_archive(&o, p, c))));
    }
    for ext in ["zip", "7z", "tar.gz", "tar.zst", "rar"] {
        let dir = t.join(format!("extraction {ext}"));
        fs::create_dir(&dir).unwrap();
        let mut o = options(&t.join(format!("prêt.{ext}")), ExtractTarget::Smart(dir.clone()), None);
        o.threads = 2;
        jobs.push((format!("extraire {ext}"), dir, Box::new(move |p, c| extract_archive(&o, p, c))));
    }
    jobs
}

#[test]
fn cancel_stops_quickly_and_leaves_nothing() {
    let t = TempDir::new().unwrap();
    for (name, dir, job) in long_jobs(t.path(), 96 << 20) {
        let (tracker, cancel) = (Arc::new(ProgressTracker::silent("x")), CancelToken::new());
        let (tr, c) = (tracker.clone(), cancel.clone());
        let h = std::thread::spawn(move || job(&tr, &c));
        // Annule dès que le travail a vraiment commencé.
        while tracker.snapshot().percent.unwrap_or(0.0) == 0.0 && !h.is_finished() {
            std::thread::sleep(Duration::from_micros(200));
        }
        cancel.cancel();
        let since = Instant::now();
        while !h.is_finished() {
            assert!(since.elapsed() < Duration::from_secs(5), "{name} : annulation bloquée");
            std::thread::sleep(Duration::from_millis(2));
        }
        println!("{name:20} arrêté en {:?}", since.elapsed());
        assert!(matches!(h.join().unwrap(), Err(Error::Cancelled)), "{name}");
        assert_only(&dir, &[]);
    }
}

#[test]
fn pause_freezes_work_and_clock_then_resumes() {
    let t = TempDir::new().unwrap();
    std::thread::scope(|s| {
        for (name, _, job) in long_jobs(t.path(), 40 << 20) {
            s.spawn(move || {
                let (tracker, cancel) = (Arc::new(ProgressTracker::silent("x")), CancelToken::new());
                let (tr, c) = (tracker.clone(), cancel.clone());
                let h = std::thread::spawn(move || job(&tr, &c));
                while tracker.snapshot().percent.unwrap_or(0.0) == 0.0 && !h.is_finished() {
                    std::thread::sleep(Duration::from_micros(200));
                }
                cancel.set_paused(true);
                tracker.set_paused(true);
                // Le temps que les blocs déjà commencés se terminent.
                let mut a = tracker.snapshot();
                for _ in 0..40 {
                    std::thread::sleep(Duration::from_millis(1500));
                    let last = std::mem::replace(&mut a, tracker.snapshot());
                    if last.bytes_done == a.bytes_done {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(500));
                let b = tracker.snapshot();
                assert!(!h.is_finished(), "{name} : la pause n'a rien suspendu");
                assert!(b.paused);
                assert_eq!((a.bytes_done, a.elapsed_ms), (b.bytes_done, b.elapsed_ms), "{name}");
                cancel.set_paused(false);
                tracker.set_paused(false);
                let done = h.join().unwrap().unwrap();
                assert_eq!(done.bytes_processed, 40 << 20, "{name}");
                assert_eq!(tracker.snapshot().percent.map(|p| p > 99.9), Some(true), "{name}");
            });
        }
    });
}

#[test]
fn cancel_before_start() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    let cancel = CancelToken::new();
    cancel.cancel();
    let o = CreateOptions {
        inputs,
        output_path: t.path().join("a.zip"),
        format: ArchiveFormat::Zip,
        level: CompressionLevel::Normal,
        password: None,
        threads: 2,
        exclude_junk: false,
    };
    let r = create_archive(&o, &ProgressTracker::silent("x"), &cancel);
    assert!(matches!(r, Err(Error::Cancelled)));
    assert_only(t.path(), &["projet"]);
}

#[test]
fn progress_only_moves_forward_and_always_gives_an_estimate() {
    let t = TempDir::new().unwrap();
    let src = t.path().join("s.bin");
    fs::write(&src, noise(120 << 20, 7)).unwrap();
    let seen = Arc::new(std::sync::Mutex::new(Vec::<ProgressEvent>::new()));
    let sink = seen.clone();
    let tracker = ProgressTracker::new("create", move |e| sink.lock().unwrap().push(e));
    let o = CreateOptions {
        inputs: vec![src],
        output_path: t.path().join("a.zip"),
        format: ArchiveFormat::Zip,
        level: CompressionLevel::Normal,
        password: None,
        threads: 1,
        exclude_junk: false,
    };
    create_archive(&o, &tracker, &CancelToken::new()).unwrap();
    let seen = seen.lock().unwrap();
    assert!(seen.windows(2).all(|w| w[0].percent <= w[1].percent));
    assert_eq!(seen.last().unwrap().percent, Some(100.0));
    // La justesse du temps restant est vérifiée dans `progress.rs`, avec une horloge maîtrisée :
    // ici, elle dépendrait de la charge de la machine.
    let running = |e: &&ProgressEvent| e.elapsed_ms > 800 && e.bytes_done > 0 && e.percent < Some(100.0);
    assert!(seen.iter().filter(running).all(|e| e.eta_ms.is_some()));
}

/// Juste après l'écriture d'un fichier encore ouvert, la liste d'un dossier Windows donne souvent, pas
/// toujours, une taille périmée : d'où ces nombreux essais.
#[test]
fn keeps_files_still_open_in_another_program() {
    let t = TempDir::new().unwrap();
    let content = noise(100_000, 5);
    let formats = [ArchiveFormat::Zip, ArchiveFormat::SevenZ, ArchiveFormat::Tar];
    let mut wrong = Vec::new();
    for i in 0..90 {
        let folder = t.path().join(format!("projet {i}"));
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("autre.bin"), &content).unwrap();
        let mut open = fs::File::create(folder.join("ouvert.bin")).unwrap();
        open.write_all(&content).unwrap();
        let (archive, out) = (t.path().join(format!("{i}.archive")), t.path().join(format!("sortie {i}")));
        create(&[folder], &archive, formats[i % 3], None).unwrap();
        extract(&archive, &out, None).unwrap();
        if fs::read(out.join(format!("projet {i}/ouvert.bin"))).unwrap() != content {
            wrong.push(i);
        }
    }
    assert!(wrong.is_empty(), "contenu perdu aux essais {wrong:?}");
}

// ---------------------------------------------------------------- Destination et conflits

#[test]
fn conflicts_follow_the_policy() {
    let t = TempDir::new().unwrap();
    let src = t.path().join("doc.txt");
    fs::write(&src, "nouveau").unwrap();
    let archive = t.path().join("a.zip");
    create(&[src], &archive, ArchiveFormat::Zip, None).unwrap();
    let with = |policy| {
        let out = TempDir::new_in(t.path()).unwrap();
        fs::write(out.path().join("doc.txt"), "ancien").unwrap();
        let mut o = options(&archive, ExtractTarget::Custom(out.path().to_path_buf()), None);
        o.conflict = policy;
        (run(&o), out)
    };
    let read = |d: &TempDir, n: &str| fs::read_to_string(d.path().join(n)).unwrap();

    let (r, d) = with(ConflictPolicy::KeepBoth);
    r.unwrap();
    assert_eq!((read(&d, "doc.txt"), read(&d, "doc 2.txt")), ("ancien".into(), "nouveau".into()));
    let (r, d) = with(ConflictPolicy::Overwrite);
    r.unwrap();
    assert_eq!(read(&d, "doc.txt"), "nouveau");
    assert_only(d.path(), &["doc.txt"]);
    let (r, d) = with(ConflictPolicy::Skip);
    assert_eq!(r.unwrap().skipped, 1);
    assert_eq!(read(&d, "doc.txt"), "ancien");
    let (r, d) = with(ConflictPolicy::Fail);
    assert!(matches!(r, Err(Error::AlreadyExists(_))));
    assert_eq!(read(&d, "doc.txt"), "ancien");
}

#[test]
fn smart_target_avoids_useless_folders() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    let one = t.path().join("projet.zip");
    create(&inputs, &one, ArchiveFormat::Zip, None).unwrap();
    let many = t.path().join("lot.tar.gz");
    create(&[inputs[0].join("log.txt"), inputs[0].join("vide.txt")], &many, ArchiveFormat::TarGz, None).unwrap();

    let out = t.path().join("out");
    let smart = |a: &Path| run(&options(a, ExtractTarget::Smart(out.clone()), None)).unwrap().output_path;
    // Un seul élément à la racine, du même nom que l'archive : pas de « projet/projet ».
    assert_eq!(smart(&one), out.join("projet"));
    assert_same_tree(&inputs[0], &out.join("projet"));
    // Une seconde fois : rien n'est écrasé.
    assert_eq!(smart(&one), out.join("projet 2"));
    assert_eq!(smart(&many), out.join("lot"));
    assert_eq!(smart(&many), out.join("lot 2"));
    assert_only(&out, &["projet", "projet 2", "lot", "lot 2"]);
}

#[test]
fn extracts_only_the_selection() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    for (format, ext) in CREATABLE {
        let archive = t.path().join(format!("a.{ext}"));
        create(&inputs, &archive, format, None).unwrap();
        let out = t.path().join(format!("sel {ext}"));
        let mut o = options(&archive, ExtractTarget::Custom(out.clone()), None);
        o.selected_entries = vec!["projet/src".into(), "projet/vide.txt".into()];
        run(&o).unwrap();
        assert_only(&out.join("projet"), &["src", "vide.txt"]);

        let out = t.path().join(format!("un {ext}"));
        o.target = ExtractTarget::Custom(out.clone());
        o.selected_entries = vec!["projet/src/main.rs".into()];
        o.single_file = true;
        run(&o).unwrap();
        assert_only(&out.join("projet/src"), &["main.rs"]);
    }
}

#[test]
fn preview_text_and_binary() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    for (format, ext) in CREATABLE {
        let archive = t.path().join(format!("a.{ext}"));
        create(&inputs, &archive, format, None).unwrap();
        match preview_entry(&archive, "projet/src/main.rs", None).unwrap() {
            PreviewContent::Text { text, language, truncated, .. } => {
                assert!(text.contains("bonjour") && language == "rust" && !truncated, "{ext}");
            }
            other => panic!("{ext} : {other:?}"),
        }
        assert!(matches!(preview_entry(&archive, "projet/gros.bin", None).unwrap(), PreviewContent::Text { truncated: true, .. } | PreviewContent::Binary { .. }));
        assert!(matches!(preview_entry(&archive, "absent", None), Err(Error::EntryNotFound(_))));
    }
    assert!(preview_entry(&data("version.rar"), "VERSION", None).is_ok());
}

// ---------------------------------------------------------------- Sécurité

fn evil_zip(path: &Path, name: &str) {
    let mut zw = zip::ZipWriter::new(fs::File::create(path).unwrap());
    zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
    zw.write_all(b"pwned").unwrap();
    zw.finish().unwrap();
}

#[test]
fn blocks_zip_slip() {
    let t = TempDir::new().unwrap();
    let evil = t.path().join("evil.zip");
    evil_zip(&evil, "../escaped.txt");
    let e = extract(&evil, &t.path().join("sandbox"), None).unwrap_err();
    assert!(matches!(e, Error::UnsafePath { .. }));
    assert_only(t.path(), &["evil.zip"]);
}

/// Équivalent Windows de `blocks_escapes_through_links`, avec ce qui n'existe que là : jonctions,
/// lettres de lecteur, barres inversées, partages réseau.
#[cfg(windows)]
#[test]
fn blocks_escapes_through_windows_links() {
    let t = TempDir::new().unwrap();
    let outside = t.path().join("dehors");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("témoin.txt"), "intact").unwrap();

    // Une jonction déjà présente dans la destination : tout compte peut en créer.
    for policy in [ConflictPolicy::KeepBoth, ConflictPolicy::Overwrite, ConflictPolicy::Skip, ConflictPolicy::Fail] {
        let dest = t.path().join(format!("{policy:?}"));
        fs::create_dir(&dest).unwrap();
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(dest.join("piège")).arg(&outside).output().unwrap();
        assert!(made.status.success());
        let evil = t.path().join("evil.zip");
        for name in ["piège/x.txt", "PIÈGE/témoin.txt", "piège/sous/dossier/x.txt"] {
            evil_zip(&evil, name);
            let o = ExtractOptions { conflict: policy, ..options(&evil, ExtractTarget::Custom(dest.clone()), None) };
            assert!(matches!(run(&o), Err(Error::UnsafePath { .. })), "{name} {policy:?}");
        }
        // Un fichier du même nom que la jonction ne la traverse pas non plus.
        evil_zip(&evil, "piège");
        let _ = run(&ExtractOptions { conflict: policy, ..options(&evil, ExtractTarget::Custom(dest.clone()), None) });
        assert_only(&outside, &["témoin.txt"]);
        assert_eq!(fs::read_to_string(outside.join("témoin.txt")).unwrap(), "intact");
    }

    // Des liens livrés par l'archive, chacun suivi d'un fichier qui tente de passer à travers.
    let absolute = outside.to_string_lossy().into_owned();
    let verbatim = format!(r"\\?\{absolute}");
    let drive_relative = absolute.replacen('\\', "", 1);
    let slashed = absolute.replace('\\', "/");
    let targets = [
        &absolute, &verbatim, &drive_relative, &slashed, "../dehors", r"..\dehors", r"x\..\..\dehors", ".. /dehors",
        "...", r"\Windows", "/Windows", r"\\localhost\c$\Windows", "//localhost/c$/Windows", "C:",
    ];
    for (i, target) in targets.into_iter().enumerate() {
        let tar_path = t.path().join("evil.tar");
        let mut b = tar::Builder::new(fs::File::create(&tar_path).unwrap());
        for kind in [tar::EntryType::Symlink, tar::EntryType::Link] {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(kind);
            h.set_size(0);
            let name = if kind == tar::EntryType::Symlink { "sortie" } else { "dur" };
            h.set_path(name).unwrap();
            h.set_link_name_literal(target).unwrap();
            h.set_cksum();
            b.append(&h, std::io::empty()).unwrap();
        }
        let mut h = tar::Header::new_gnu();
        h.set_size(5);
        b.append_data(&mut h, "sortie/pwned.txt", &b"pwned"[..]).unwrap();
        b.finish().unwrap();
        drop(b);
        let zip = t.path().join("evil-lien.zip");
        let mut zw = zip::ZipWriter::new(fs::File::create(&zip).unwrap());
        zw.add_symlink("sortie", target, zip::write::SimpleFileOptions::default()).unwrap();
        zw.finish().unwrap();
        let rar = t.path().join("evil-lien.rar");
        stored_rar(&rar, &[("sortie", RarItem::Link(target))]);

        for (kind, archive) in [("tar", &tar_path), ("zip", &zip), ("rar", &rar)] {
            let dest = t.path().join(format!("{kind} {i}"));
            // Refuser toute l'archive convient aussi.
            if extract(archive, &dest, None).is_err() {
                continue;
            }
            for name in ["sortie", "dur"] {
                let found = dest.join(name).symlink_metadata();
                assert!(!found.is_ok_and(|m| m.is_symlink()), "{kind} : lien vers {target}");
            }
        }
        assert_only(&outside, &["témoin.txt"]);
    }

    // Un lien honnête, lui, est recréé dès que Windows le permet.
    let tar_path = t.path().join("bon.tar");
    let mut b = tar::Builder::new(fs::File::create(&tar_path).unwrap());
    let mut h = tar::Header::new_gnu();
    h.set_size(3);
    b.append_data(&mut h, "d/bon.txt", &b"bon"[..]).unwrap();
    for (name, target) in [("d/lien", "bon.txt"), ("dossier", "d")] {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        b.append_link(&mut h, name, target).unwrap();
    }
    b.finish().unwrap();
    drop(b);
    let dest = t.path().join("bon");
    let done = extract(&tar_path, &dest, None).unwrap();
    if links_allowed() {
        assert_eq!(done.skipped, 0);
        assert_eq!(fs::read_to_string(dest.join("d/lien")).unwrap(), "bon");
        assert_eq!(fs::read_to_string(dest.join("dossier/bon.txt")).unwrap(), "bon");
    } else {
        assert_eq!(done.skipped, 2);
    }
}

/// Tout ce que contient un dossier, avec la cible des liens, pour comprendre un échec à distance.
fn tree(dir: &Path) -> String {
    let mut lines = Vec::new();
    for entry in fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        match fs::read_link(&entry) {
            Ok(target) => lines.push(format!("{} -> {}", entry.display(), target.display())),
            Err(_) if entry.is_dir() => lines.push(tree(&entry)),
            Err(_) => lines.push(entry.display().to_string()),
        }
    }
    lines.sort();
    lines.join("\n")
}

/// Un lien doit mener au fichier extrait, même quand Windows oblige à renommer celui-ci.
#[test]
fn links_follow_adapted_names() {
    let t = TempDir::new().unwrap();
    let files = [("aux.txt", "aux"), ("nul.d/a:b?.txt", "deux-points"), ("con/x.", "point")];
    let links = [
        ("lien", "aux.txt", "aux"),
        ("sous/lien", "../nul.d/a:b?.txt", "deux-points"),
        ("nul.d/retour", ".././con//x.", "point"),
        ("absent", "rendez:vous", ""),
    ];
    let archive = t.path().join("a.tar");
    let mut b = tar::Builder::new(fs::File::create(&archive).unwrap());
    for (name, content) in files {
        let mut h = tar::Header::new_gnu();
        h.set_size(content.len() as u64);
        h.set_mode(0o644);
        b.append_data(&mut h, name, content.as_bytes()).unwrap();
    }
    for (name, target) in links.iter().map(|l| (l.0, l.1)).chain([("dossier", "nul.d")]) {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        h.set_path(name).unwrap();
        h.set_link_name_literal(target).unwrap();
        h.set_cksum();
        b.append(&h, std::io::empty()).unwrap();
    }
    b.finish().unwrap();
    drop(b);
    let out = t.path().join("out");
    let done = extract(&archive, &out, None).unwrap();
    if !links_allowed() {
        assert_eq!(done.skipped, 5);
        return;
    }
    let found = tree(&out);
    assert_eq!(done.skipped, 0, "{found}");
    // Le lien porte lui aussi un nom adapté : `nul.d/retour` se trouve dans `_nul.d` sous Windows.
    let expected: &[&str] = if cfg!(windows) {
        &["_aux.txt", "_con/x_", "_nul.d/a_b_.txt"]
    } else {
        &["aux.txt", "con/x.", "nul.d/a:b?.txt"]
    };
    for path in expected {
        assert!(out.join(path).is_file(), "{path} absent :\n{found}");
    }
    for (name, target, content) in links {
        let link = rarar_core::platform::disk_path(&out, name);
        let read = fs::read_to_string(&link);
        if content.is_empty() {
            // Cible absente de l'archive : le lien existe, sans mener nulle part.
            assert!(link.symlink_metadata().is_ok_and(|m| m.is_symlink()), "{name} :\n{found}");
            assert!(read.is_err(), "{name} :\n{found}");
        } else {
            assert_eq!(read.ok().as_deref(), Some(content), "{name} vers {target} :\n{found}");
        }
        if cfg!(unix) {
            assert_eq!(fs::read_link(&link).unwrap(), Path::new(target), "cible inchangée");
        }
    }
    assert!(out.join("dossier").is_dir(), "{found}");
    assert_eq!(fs::read_dir(out.join("dossier")).unwrap().count(), 2);
}

/// Un lien vers un dossier peut passer par d'autres liens, rangés avant ou après lui dans l'archive.
#[test]
fn chained_links_reach_their_folder() {
    let t = TempDir::new().unwrap();
    let archive = t.path().join("a.tar");
    let mut b = tar::Builder::new(fs::File::create(&archive).unwrap());
    let folders = [("a", "b"), ("b", "c"), ("c", "vrai"), ("d", "c"), ("à travers", "a/sous")];
    let others = [("vers-fichier", "a/note.txt"), ("boucle1", "boucle2"), ("boucle2", "boucle1")];
    for (name, target) in folders.iter().chain(&others) {
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        h.set_path(name).unwrap();
        h.set_link_name_literal(target).unwrap();
        h.set_cksum();
        b.append(&h, std::io::empty()).unwrap();
    }
    for name in ["vrai/note.txt", "vrai/sous/note.txt"] {
        let mut h = tar::Header::new_gnu();
        h.set_size(name.len() as u64);
        h.set_mode(0o644);
        b.append_data(&mut h, name, name.as_bytes()).unwrap();
    }
    b.finish().unwrap();
    drop(b);
    let out = t.path().join("out");
    let done = extract(&archive, &out, None).unwrap();
    if !links_allowed() {
        assert_eq!(done.skipped, 8);
        return;
    }
    let found = tree(&out);
    assert_eq!(done.skipped, 0, "{found}");
    for (name, _) in folders {
        let expected = if name == "à travers" { "vrai/sous/note.txt" } else { "vrai/note.txt" };
        let link = out.join(name);
        assert!(fs::read_dir(&link).is_ok(), "{name} ne s'ouvre pas :\n{found}");
        assert_eq!(fs::read_to_string(link.join("note.txt")).ok().as_deref(), Some(expected), "{name} :\n{found}");
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileTypeExt;
            let kind = link.symlink_metadata().unwrap().file_type();
            assert!(kind.is_symlink_dir(), "{name} n'est pas un lien de dossier :\n{found}");
        }
    }
    assert_eq!(fs::read_to_string(out.join("vers-fichier")).unwrap(), "vrai/note.txt");
    assert!(out.join("boucle1").symlink_metadata().is_ok_and(|m| m.is_symlink()), "{found}");
}

#[cfg(unix)]
#[test]
fn blocks_escapes_through_links() {
    use std::os::unix::fs::symlink;
    let t = TempDir::new().unwrap();
    let outside = t.path().join("dehors");
    fs::create_dir(&outside).unwrap();

    // Un lien déjà présent dans la destination.
    let dest = t.path().join("dest");
    fs::create_dir(&dest).unwrap();
    symlink(&outside, dest.join("piège")).unwrap();
    let evil = t.path().join("evil.zip");
    evil_zip(&evil, "piège/x.txt");
    assert!(matches!(extract(&evil, &dest, None), Err(Error::UnsafePath { .. })));

    // Un lien livré par l'archive, suivi d'un fichier qui tente de passer à travers.
    let tar_path = t.path().join("evil.tar");
    let mut b = tar::Builder::new(fs::File::create(&tar_path).unwrap());
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Symlink);
    h.set_size(0);
    b.append_link(&mut h, "sortie", &outside).unwrap();
    let mut h = tar::Header::new_gnu();
    h.set_size(5);
    h.set_mode(0o4777);
    b.append_data(&mut h, "sortie/pwned.txt", &b"pwned"[..]).unwrap();
    b.finish().unwrap();
    let dest = t.path().join("dest2");
    let s = extract(&tar_path, &dest, None).unwrap();
    assert_eq!(s.skipped, 1);
    assert_only(&outside, &[]);
    // Et setuid n'est jamais transmis.
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(fs::metadata(dest.join("sortie/pwned.txt")).unwrap().permissions().mode() & 0o7000, 0);
}

#[test]
fn damaged_archives_fail_cleanly() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    let mut cases: Vec<PathBuf> = CREATABLE
        .iter()
        .map(|(format, ext)| {
            let p = t.path().join(format!("a.{ext}"));
            create(&inputs, &p, *format, None).unwrap();
            p
        })
        .collect();
    let rar = t.path().join("a.rar");
    stored_rar(&rar, &[("f", RarItem::File(&noise(1 << 20, 8)))]);
    cases.push(rar);
    for path in cases {
        let mut bytes = fs::read(&path).unwrap();
        let mid = bytes.len() / 2;
        for b in &mut bytes[mid..mid + 64] {
            *b ^= 0x5A;
        }
        fs::write(&path, bytes).unwrap();
        let out = t.path().join("sortie");
        let e = extract(&path, &out, None).unwrap_err();
        assert!(matches!(e, Error::Corrupt(_)), "{} : {e:?}", path.display());
        assert!(!out.exists());
        // Tronquée, y compris jusqu'à presque rien.
        let bytes = fs::read(&path).unwrap();
        for keep in [bytes.len() / 3, 40, 8] {
            fs::write(&path, &bytes[..keep]).unwrap();
            assert!(extract(&path, &out, None).is_err(), "{} coupée à {keep}", path.display());
            assert!(!out.exists());
        }
    }
    let e = list_archive(&t.path().join("absent.zip"), None).unwrap_err();
    assert_eq!(e.code(), "not_found");
    fs::write(t.path().join("x.docx.txt"), "texte").unwrap();
    assert_eq!(list_archive(&t.path().join("x.docx.txt"), None).unwrap_err().code(), "unsupported");
}

#[cfg(target_os = "macos")]
#[test]
fn quarantine_follows_extracted_files() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    let archive = t.path().join("a.zip");
    create(&inputs, &archive, ArchiveFormat::Zip, None).unwrap();
    let mark = b"0083;00000000;Safari;";
    xattr::set(&archive, "com.apple.quarantine", mark).unwrap();
    let out = t.path().join("out");
    extract(&archive, &out, None).unwrap();
    for p in ["projet", "projet/outil", "projet/lecture seule", "projet/src/main.rs"] {
        let q = xattr::get(out.join(p), "com.apple.quarantine").unwrap();
        assert!(q.is_some_and(|q| q.starts_with(b"0083")), "{p}");
    }
}

/// Équivalent Windows de `quarantine_follows_extracted_files`.
#[cfg(windows)]
#[test]
fn mark_of_the_web_follows_extracted_files() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    let archive = t.path().join("a.zip");
    create(&inputs, &archive, ArchiveFormat::Zip, None).unwrap();
    let mark = "[ZoneTransfer]\r\nZoneId=3\r\n";
    fs::write(format!("{}:Zone.Identifier", archive.display()), mark).unwrap();
    let out = t.path().join("out");
    extract(&archive, &out, None).unwrap();
    for p in ["projet/log.txt", "projet/vide.txt", "projet/src/main.rs"] {
        let stream = format!("{}:Zone.Identifier", out.join(p).display());
        assert_eq!(fs::read_to_string(stream).unwrap(), mark, "{p}");
    }
    // La marque ne doit pas changer les dates.
    assert_same_tree(&inputs[0], &out.join("projet"));
}

/// Des noms courants sous Linux, dangereux ou impossibles sous Windows.
#[cfg(windows)]
#[test]
fn unusual_names_extract_safely() {
    let t = TempDir::new().unwrap();
    let archive = t.path().join("a.zip");
    let mut zw = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    let names = ["note.txt:cache", "nul.txt", "fin.", "d /x?.log", "A.txt", "a.txt", "...  /haut.txt"];
    for name in names {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(name.as_bytes()).unwrap();
    }
    zw.finish().unwrap();
    let out = t.path().join("out");
    let done = extract(&archive, &out, None).unwrap();
    assert_eq!((done.files_processed, done.skipped), (names.len() as u64, 0));
    // Lequel des deux « a.txt » reçoit un numéro dépend de l'ordre des threads.
    let mut found: Vec<_> =
        fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap().to_lowercase()).collect();
    found.sort();
    assert_eq!(found, ["_____", "_nul.txt", "a 2.txt", "a.txt", "d_", "fin_", "note.txt_cache"]);
    assert_eq!(fs::read_to_string(out.join("d_/x_.log")).unwrap(), "d /x?.log");
    assert_only(t.path(), &["a.zip", "out"]);
}

#[cfg(windows)]
#[test]
fn a_locked_file_is_reported() {
    use std::os::windows::fs::OpenOptionsExt;
    let t = TempDir::new().unwrap();
    let file = t.path().join("ouvert.txt");
    fs::write(&file, "x").unwrap();
    let _lock = fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
    for format in [ArchiveFormat::Zip, ArchiveFormat::SevenZ, ArchiveFormat::TarGz] {
        let e = create(std::slice::from_ref(&file), &t.path().join("a"), format, None).unwrap_err();
        assert_eq!(e.code(), "in_use", "{e}");
    }
    assert_only(t.path(), &["ouvert.txt"]);
}

// ---------------------------------------------------------------- Compatibilité avec d'autres outils

#[cfg(windows)]
const BSDTAR: &str = r"C:\Windows\System32\tar.exe";

#[cfg(windows)]
fn succeeds(c: &mut std::process::Command) {
    let o = c.output().unwrap();
    assert!(o.status.success(), "{c:?}\n{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
}

#[cfg(windows)]
fn powershell(script: String) {
    let script = format!("$ErrorActionPreference='Stop'; {script}");
    succeeds(std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &script]));
}

/// `tar.exe` ne lit que les noms de la page de code de Windows : accents oui, emoji non.
#[cfg(windows)]
fn plain_tree(root: &Path) -> PathBuf {
    let p = root.join("simple/projet");
    fs::create_dir_all(p.join("dossier")).unwrap();
    fs::write(p.join("gros.bin"), noise(3 * 1024 * 1024 + 5, 3)).unwrap();
    fs::write(p.join("dossier/été.txt"), "accents").unwrap();
    p
}

/// Équivalent Windows de `system_tools_read_our_archives`.
#[cfg(windows)]
#[test]
fn windows_tools_read_our_archives() {
    use std::process::Command;
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    // .NET, puis le dossier compressé de l'Explorateur.
    for level in [CompressionLevel::Store, CompressionLevel::Normal] {
        let zip = t.path().join(format!("{level:?}.zip"));
        create_level(&inputs, &zip, ArchiveFormat::Zip, None, level).unwrap();
        let (net, shell) = (t.path().join(format!("net {level:?}")), t.path().join(format!("shell {level:?}")));
        fs::create_dir(&shell).unwrap();
        powershell(format!(
            "Expand-Archive '{0}' '{1}'; $s = New-Object -ComObject Shell.Application; \
             $s.NameSpace('{2}').CopyHere($s.NameSpace('{0}').Items(), 0x614)",
            zip.display(), net.display(), shell.display()
        ));
        for out in [net, shell] {
            for file in ["log.txt", "gros.bin", "vide.txt", "src/main.rs", "src/profond/encore/été à Noël ❤️.txt"] {
                assert!(fs::read(inputs[0].join(file)).unwrap() == fs::read(out.join("projet").join(file)).unwrap(), "{file} dans {}", out.display());
            }
        }
    }
    // libarchive, y compris l'AES des ZIP.
    let plain = plain_tree(t.path());
    for (name, format, password) in [
        ("aes.zip", ArchiveFormat::Zip, Some("secret")),
        ("a.7z", ArchiveFormat::SevenZ, None),
        ("a.tar", ArchiveFormat::Tar, None),
        ("a.tar.gz", ArchiveFormat::TarGz, None),
    ] {
        let archive = t.path().join(name);
        create(std::slice::from_ref(&plain), &archive, format, password).unwrap();
        let out = t.path().join(format!("bsdtar {name}"));
        fs::create_dir(&out).unwrap();
        let mut c = Command::new(BSDTAR);
        c.arg("-xf").arg(&archive);
        if let Some(p) = password {
            c.args(["--passphrase", p]);
        }
        succeeds(c.arg("-C").arg(&out));
        assert_same_tree(&plain, &out.join("projet"));
    }
}

/// Équivalent Windows de `reads_archives_made_by_system_tools`.
#[cfg(windows)]
#[test]
fn reads_archives_made_by_windows_tools() {
    use std::process::Command;
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    let net = t.path().join("net.zip");
    powershell(format!("Compress-Archive '{}' '{}'", inputs[0].display(), net.display()));
    let out = t.path().join("sortie net");
    extract(&net, &out, None).unwrap();
    assert!(fs::read(out.join("projet/gros.bin")).unwrap() == fs::read(inputs[0].join("gros.bin")).unwrap());
    assert!(out.join("projet/src/profond/encore/été à Noël ❤️.txt").exists());

    let plain = plain_tree(t.path());
    for (name, options, password) in [
        ("bsd.7z", &[][..], None),
        ("bsd.tar", &[], None),
        ("bsd.tar.gz", &[], None),
        ("bsd.zip", &[], None),
        ("zipcrypto.zip", &["--options", "zip:encryption=traditional", "--passphrase", "secret"], Some("secret")),
        ("aes.zip", &["--options", "zip:encryption=aes256", "--passphrase", "secret"], Some("secret")),
    ] {
        let archive = t.path().join(name);
        succeeds(Command::new(BSDTAR).arg("-a").args(options).arg("-cf").arg(&archive).arg("projet").current_dir(t.path().join("simple")));
        let out = t.path().join(format!("sortie {name}"));
        extract(&archive, &out, password).unwrap_or_else(|e| panic!("{name} : {e}"));
        assert_same_tree(&plain, &out.join("projet"));
        assert_only(&out, &["projet"]);
        if password.is_some() {
            assert!(matches!(extract(&archive, &t.path().join("non"), None), Err(Error::PasswordRequired)));
            assert!(matches!(extract(&archive, &t.path().join("non"), Some("faux")), Err(Error::InvalidPassword)));
        }
    }
}

/// Les archives doivent s'ouvrir ailleurs que dans RARAR.
#[cfg(target_os = "macos")]
#[test]
fn system_tools_read_our_archives() {
    use std::process::Command;
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    let ok = |c: &mut Command| {
        let o = c.output().unwrap();
        assert!(o.status.success(), "{c:?}\n{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    };
    for level in [CompressionLevel::Store, CompressionLevel::Normal] {
        let zip = t.path().join(format!("{level:?}.zip"));
        create_level(&inputs, &zip, ArchiveFormat::Zip, None, level).unwrap();
        ok(Command::new("/usr/bin/unzip").arg("-tq").arg(&zip));
        // `ditto` est le moteur de l'Utilitaire d'archive.
        let out = t.path().join(format!("ditto {level:?}"));
        ok(Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(&zip).arg(&out));
        assert_same_tree(&inputs[0], &out.join("projet"));
    }
    // libarchive sait lire l'AES des ZIP, sauf pour les liens, mais pas celui des 7z.
    let zip = t.path().join("aes.zip");
    let without_links = t.path().join("sans liens/projet");
    fs::create_dir_all(&without_links).unwrap();
    fs::copy(inputs[0].join("gros.bin"), without_links.join("gros.bin")).unwrap();
    fs::write(without_links.join("cœur ❤️.txt"), "nom en UTF-8").unwrap();
    create(std::slice::from_ref(&without_links), &zip, ArchiveFormat::Zip, Some("secret")).unwrap();
    let sz = t.path().join("a.7z");
    create(&inputs, &sz, ArchiveFormat::SevenZ, None).unwrap();
    for (archive, extra, original) in
        [(zip, vec!["--passphrase", "secret"], &without_links), (sz, vec![], &inputs[0])]
    {
        let out = t.path().join(format!("bsdtar {}", archive.extension().unwrap().to_string_lossy()));
        fs::create_dir(&out).unwrap();
        ok(Command::new("/usr/bin/bsdtar").arg("-xpf").arg(&archive).args(extra).arg("-C").arg(&out));
        assert_same_tree(original, &out.join("projet"));
    }
}

#[cfg(target_os = "linux")]
fn outil(program: &str, arguments: &[&str], folder: &Path) {
    let o = std::process::Command::new(program).args(arguments).current_dir(folder).output();
    let o = o.unwrap_or_else(|e| panic!("{program} est nécessaire à ce test : {e}"));
    let text = [o.stdout, o.stderr].concat();
    assert!(o.status.success(), "{program} {arguments:?}\n{}", String::from_utf8_lossy(&text));
}

/// Équivalent Linux de `system_tools_read_our_archives`.
#[cfg(target_os = "linux")]
#[test]
fn linux_tools_read_our_archives() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    for (name, format, password) in [
        ("a.zip", ArchiveFormat::Zip, None),
        ("aes.zip", ArchiveFormat::Zip, Some("secret")),
        ("a.7z", ArchiveFormat::SevenZ, None),
        ("aes.7z", ArchiveFormat::SevenZ, Some("secret")),
        ("a.tar", ArchiveFormat::Tar, None),
        ("a.tar.gz", ArchiveFormat::TarGz, None),
        ("a.tar.zst", ArchiveFormat::TarZst, None),
    ] {
        create(&inputs, &t.path().join(name), format, password).unwrap();
        let out = t.path().join(format!("sortie {name}"));
        fs::create_dir(&out).unwrap();
        let archive = format!("../{name}");
        match (format, password) {
            (ArchiveFormat::Zip, None) => outil("unzip", &["-q", &archive], &out),
            (ArchiveFormat::Zip | ArchiveFormat::SevenZ, _) => {
                outil("7z", &["t", &format!("-p{}", password.unwrap_or_default()), &archive], &out);
                // 7z ne restaure pas tous les droits : seul le contenu est vérifié, par lui-même.
                continue;
            }
            _ => outil("tar", &["-xpf", &archive], &out),
        }
        assert_same_tree(&inputs[0], &out.join("projet"));
    }
}

/// Équivalent Linux de `reads_archives_made_by_system_tools`.
#[cfg(target_os = "linux")]
#[test]
fn reads_archives_made_by_linux_tools() {
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    outil("zip", &["-qry", "a.zip", "projet"], t.path());
    outil("zip", &["-qry", "-P", "secret", "zipcrypto.zip", "projet"], t.path());
    outil("7z", &["a", "-snl", "a.7z", "projet"], t.path());
    outil("7z", &["a", "-snl", "-psecret", "-mhe=on", "aes.7z", "projet"], t.path());
    outil("tar", &["-cf", "a.tar", "projet"], t.path());
    outil("tar", &["-czf", "a.tgz", "projet"], t.path());
    outil("tar", &["--zstd", "-cf", "a.tar.zst", "projet"], t.path());
    for (name, password) in [
        ("a.zip", None),
        ("zipcrypto.zip", Some("secret")),
        ("a.7z", None),
        ("aes.7z", Some("secret")),
        ("a.tar", None),
        ("a.tgz", None),
        ("a.tar.zst", None),
    ] {
        let archive = t.path().join(name);
        let out = t.path().join(format!("sortie {name}"));
        extract(&archive, &out, password).unwrap_or_else(|e| panic!("{name} : {e}"));
        assert_same_tree(&inputs[0], &out.join("projet"));
        assert_only(&out, &["projet"]);
        if password.is_some() {
            assert!(matches!(extract(&archive, &t.path().join("non"), None), Err(Error::PasswordRequired)));
            assert!(matches!(extract(&archive, &t.path().join("non"), Some("faux")), Err(Error::InvalidPassword)));
        }
    }
}

/// Sous Linux, un nom de fichier n'est pas forcément de l'UTF-8.
#[cfg(target_os = "linux")]
#[test]
fn names_in_an_old_encoding_still_work() {
    use std::os::unix::ffi::OsStrExt;
    let latin1 = |s: &[u8]| std::ffi::OsStr::from_bytes(s).to_owned();
    let t = TempDir::new().unwrap();
    let folder = t.path().join(latin1(b"\xe9t\xe9"));
    fs::create_dir(&folder).unwrap();
    let rar = folder.join(latin1(b"caf\xe9.rar"));
    fs::copy(data("version.rar"), &rar).unwrap();
    extract(&rar, &folder.join("rar"), None).unwrap();
    assert_eq!(fs::read_to_string(folder.join("rar/VERSION")).unwrap(), "unrar-0.4.0");

    let file = folder.join(latin1(b"caf\xe9.txt"));
    fs::write(&file, "crème").unwrap();
    for (name, format) in [("a.zip", ArchiveFormat::Zip), ("a.7z", ArchiveFormat::SevenZ), ("a.tar", ArchiveFormat::Tar)] {
        let archive = folder.join(name);
        create(std::slice::from_ref(&file), &archive, format, None).unwrap();
        let out = folder.join(format!("sortie {name}"));
        assert_eq!(extract(&archive, &out, None).unwrap().files_processed, 1, "{name}");
        let only = fs::read_dir(&out).unwrap().next().unwrap().unwrap().path();
        assert_eq!(fs::read_to_string(only).unwrap(), "crème", "{name}");
    }
}

/// ZIP64 : plus de 65 535 fichiers, puis un fichier de plus de 4 Gio (creux, donc sans place).
#[test]
fn zip64_limits() {
    let t = TempDir::new().unwrap();
    let many = t.path().join("beaucoup");
    for d in 0..70 {
        let dir = many.join(d.to_string());
        fs::create_dir_all(&dir).unwrap();
        for f in 0..950 {
            fs::File::create(dir.join(f.to_string())).unwrap();
        }
    }
    let huge = t.path().join("creux.bin");
    let mut f = fs::File::create(&huge).unwrap();
    f.set_len((4 << 30) + 5).unwrap();
    use std::io::{Seek, SeekFrom};
    f.seek(SeekFrom::Start(4 << 30)).unwrap();
    f.write_all(b"FIN!!").unwrap();
    drop(f);
    let tail = t.path().join("après.txt");
    fs::write(&tail, "après").unwrap();
    for (name, inputs, files) in
        [("beaucoup.zip", vec![many], 66_500), ("creux.zip", vec![huge, tail], 2)]
    {
        let archive = t.path().join(name);
        create(&inputs, &archive, ArchiveFormat::Zip, None).unwrap();
        assert_eq!(list_archive(&archive, None).unwrap().file_count, files);
        let tested =
            test_archive(&archive, None, 0, &ProgressTracker::silent("t"), &CancelToken::new()).unwrap();
        assert_eq!(tested.files_processed as usize, files);
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let o = std::process::Command::new("/usr/bin/unzip").arg("-tqq").arg(&archive).output().unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        }
    }
}

/// Et RARAR doit lire les archives des autres.
#[cfg(target_os = "macos")]
#[test]
fn reads_archives_made_by_system_tools() {
    use std::process::Command;
    let t = TempDir::new().unwrap();
    let inputs = sample_tree(t.path());
    let ok = |c: &mut Command| assert!(c.output().unwrap().status.success(), "{c:?}");
    let ditto = t.path().join("ditto.zip");
    ok(Command::new("/usr/bin/ditto").args(["-c", "-k", "--sequesterRsrc", "--keepParent"]).arg(&inputs[0]).arg(&ditto));
    let old = t.path().join("zipcrypto.zip");
    ok(Command::new("/usr/bin/zip").args(["-qry", "-P", "secret"]).arg(&old).arg("projet").current_dir(t.path()));
    for (name, format) in [("bsd.7z", "7zip"), ("bsd.tgz", "pax")] {
        let mut c = Command::new("/usr/bin/bsdtar");
        c.args(["--format", format]);
        if name.ends_with("tgz") {
            c.arg("-z");
        }
        ok(c.arg("-cf").arg(t.path().join(name)).arg("projet").current_dir(t.path()));
    }
    for (name, password) in [("ditto.zip", None), ("zipcrypto.zip", Some("secret")), ("bsd.7z", None), ("bsd.tgz", None)] {
        let archive = t.path().join(name);
        let out = t.path().join(format!("sortie {name}"));
        extract(&archive, &out, password).unwrap();
        assert_same_tree(&inputs[0], &out.join("projet"));
        assert_only(&out, &["projet"]);
    }
    assert!(matches!(extract(&old, &t.path().join("non"), None), Err(Error::PasswordRequired)));
    assert!(matches!(extract(&old, &t.path().join("non"), Some("faux")), Err(Error::InvalidPassword)));
}

/// Plusieurs travaux lancés d'un coup vers le même nom : chacun garde son résultat, entier.
#[test]
fn simultaneous_jobs_never_share_or_replace_a_name() {
    const JOBS: usize = 8;
    let t = TempDir::new().unwrap();
    let archives: Vec<PathBuf> = (0..JOBS)
        .map(|i| {
            let dir = t.path().join(format!("source {i}/projet"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("numéro"), i.to_string()).unwrap();
            fs::write(dir.with_file_name("note.txt"), i.to_string()).unwrap();
            let folder = t.path().join(format!("source {i}"));
            create(&[dir], &folder.join("lot.zip"), ArchiveFormat::Zip, None).unwrap();
            create(&[folder.join("note.txt")], &folder.join("seul.zip"), ArchiveFormat::Zip, None).unwrap();
            create(&[folder.join("projet"), folder.join("note.txt")], &folder.join("deux.zip"), ArchiveFormat::Zip, None).unwrap();
            folder
        })
        .collect();
    let all: Vec<String> = (0..JOBS).map(|i| i.to_string()).collect();
    // Lance un travail par source au même instant, et rend ce que contient chaque résultat.
    let race = |job: &(dyn Fn(usize) -> PathBuf + Sync), read: &dyn Fn(&Path) -> String| {
        let barrier = std::sync::Barrier::new(JOBS);
        let mut paths: Vec<PathBuf> = std::thread::scope(|s| {
            let started: Vec<_> = (0..JOBS)
                .map(|i| {
                    let barrier = &barrier;
                    s.spawn(move || {
                        barrier.wait();
                        job(i)
                    })
                })
                .collect();
            started.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut found: Vec<String> = paths.iter().map(|p| read(p)).collect();
        found.sort();
        assert_eq!(found, all);
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), JOBS);
    };
    let text = |p: PathBuf| fs::read_to_string(p).unwrap();
    for round in 0..15 {
        let out = t.path().join(format!("résultats {round}"));
        fs::create_dir(&out).unwrap();
        let smart = |i: usize, name: &str| {
            run(&options(&archives[i].join(name), ExtractTarget::Smart(out.clone()), None)).unwrap().output_path
        };
        race(&|i| smart(i, "lot.zip"), &|p| text(p.join("numéro")));
        race(&|i| smart(i, "seul.zip"), &|p| text(p.to_path_buf()));
        race(&|i| smart(i, "deux.zip"), &|p| {
            assert_eq!(fs::read_dir(p).unwrap().count(), 2);
            text(p.join("note.txt"))
        });
        // 8 dossiers « projet », 8 fichiers « note », 8 dossiers « deux », et rien d'autre.
        let names: Vec<String> =
            fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 3 * JOBS, "{names:?}");
        for prefix in ["projet", "note", "deux"] {
            assert_eq!(names.iter().filter(|n| n.starts_with(prefix)).count(), JOBS, "{names:?}");
        }
        let made = t.path().join(format!("créées {round}"));
        race(
            &|i| create(&[archives[i].join("note.txt")], &made.join("Archive.zip"), ArchiveFormat::Zip, None).unwrap().output_path,
            &|p| {
                let to = p.with_extension("vu");
                extract(p, &to, None).unwrap();
                text(to.join("note.txt"))
            },
        );
    }
}
