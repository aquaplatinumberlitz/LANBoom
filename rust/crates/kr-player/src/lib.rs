//! First-party player installation and verification of optional launcher artwork.
#![forbid(unsafe_code)]
use same_file::Handle;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LauncherLayers {
    pub background: Pin,
    pub hair: Pin,
    pub orb: Pin,
}
#[derive(Clone)]
pub struct LauncherLayerBytes {
    pub background: Vec<u8>,
    pub hair: Vec<u8>,
    pub orb: Vec<u8>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub path: String,
    pub payload: Pin,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    pub path: String,
    pub parts: Vec<Pin>,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Language {
    pub encoding: String,
    pub images: String,
    pub files: Vec<Entry>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: String,
    pub packs: Vec<Pack>,
    pub common: Vec<Entry>,
    pub languages: BTreeMap<String, Language>,
    pub limits: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_art: Option<Pin>,
    /// Optional transparent layers used by the animated launcher backdrop.
    /// A package without these layers keeps the static artwork path above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_layers: Option<LauncherLayers>,
    // The offline package check validates guide files; they are not part of
    // any language's game installation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub guide_images: BTreeMap<String, Pin>,
}
fn invalid() -> io::Error {
    io::Error::other("player installation integrity or path check failed")
}
pub fn relative(value: &str) -> io::Result<PathBuf> {
    if value.is_empty() || value.contains(['\\', ':', '\0']) {
        return Err(invalid());
    }
    for part in value.split('/') {
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        if part.is_empty()
            || matches!(part, "." | "..")
            || part.ends_with(['.', ' '])
            || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && matches!(stem.as_bytes()[3], b'1'..=b'9'))
        {
            return Err(invalid());
        }
    }
    Ok(PathBuf::from(value))
}
fn reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT also covers directory junctions.
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn managed_file(root: &Path, name: &str, missing_allowed: bool) -> io::Result<PathBuf> {
    let metadata = fs::symlink_metadata(root)?;
    if !metadata.is_dir() || reparse(&metadata) {
        return Err(invalid());
    }
    let name = relative(name)?;
    let mut path = root.to_path_buf();
    let mut components = name.components().peekable();
    while let Some(component) = components.next() {
        path.push(component);
        let leaf = components.peek().is_none();
        match fs::symlink_metadata(&path) {
            Ok(meta) if !reparse(&meta) && (if leaf { meta.is_file() } else { meta.is_dir() }) => {}
            Err(e) if leaf && missing_allowed && e.kind() == io::ErrorKind::NotFound => (),
            _ => return Err(invalid()),
        }
    }
    Ok(path)
}

fn ordinary(root: &Path, name: &str) -> io::Result<PathBuf> {
    managed_file(root, name, false)
}

fn runtime_log(name: &str) -> bool {
    name.rsplit('/')
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("calog.log"))
}

fn runtime_file(name: &str) -> bool {
    runtime_log(name)
        || Path::new(name)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ssd") || ext.eq_ignore_ascii_case("ini"))
}

fn make_writable(path: &Path, meta: &fs::Metadata) -> io::Result<()> {
    let mut permissions = meta.permissions();
    #[cfg(windows)]
    // On Windows this only clears the read-only attribute; it does not change ACLs.
    #[allow(clippy::permissions_set_readonly_false)]
    {
        if !permissions.readonly() {
            return Ok(());
        }
        permissions.set_readonly(false);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let wanted = if meta.is_dir() { 0o700 } else { 0o200 };
        if permissions.mode() & wanted == wanted {
            return Ok(());
        }
        permissions.set_mode(permissions.mode() | wanted);
    }
    fs::set_permissions(path, permissions)
}

fn normalize_game_tree(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if reparse(&meta) || !(meta.is_dir() || meta.is_file()) {
        return Err(invalid());
    }
    make_writable(path, &meta)?;
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            normalize_game_tree(&entry?.path())?;
        }
    }
    Ok(())
}

pub fn sha256(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut file = File::open(path)?;
    let mut buffer = [0; 65536];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(digest_hex(&hash.finalize()))
}

#[derive(Eq, Hash, PartialEq)]
struct FileIdentity {
    handle: Handle,
    length: u64,
    modified: u128,
}

fn file_identity(path: &Path) -> io::Result<FileIdentity> {
    let metadata = fs::metadata(path)?;
    let modified = metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    Ok(FileIdentity {
        handle: Handle::from_path(path)?,
        length: metadata.len(),
        modified,
    })
}

/// Cache hashes only for the duration of one verification pass. Language trees
/// intentionally hard-link the same immutable pack/common files; rehashing
/// those aliases made a normal O1 launch scan several gigabytes repeatedly.
/// Metadata is checked before and after hashing so a file changed during the
/// read is never inserted into the cache.
struct HashCache {
    values: HashMap<FileIdentity, String>,
}

impl HashCache {
    fn new() -> Self {
        Self {
            values: HashMap::new(),
        }
    }

    fn digest(&mut self, path: &Path) -> io::Result<String> {
        let Ok(identity) = file_identity(path) else {
            return sha256(path);
        };
        if let Some(value) = self.values.get(&identity) {
            return Ok(value.clone());
        }
        let value = sha256(path)?;
        if file_identity(path).is_ok_and(|after| after == identity) {
            self.values.insert(identity, value.clone());
        }
        Ok(value)
    }
}

fn digest_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
fn checked(root: &Path, pin: &Pin) -> io::Result<PathBuf> {
    let path = ordinary(root, &pin.path)?;
    if fs::metadata(&path)?.len() != pin.bytes || sha256(&path)? != pin.sha256 {
        return Err(invalid());
    }
    Ok(path)
}

fn checked_cached(root: &Path, pin: &Pin, cache: &mut HashCache) -> io::Result<PathBuf> {
    let path = ordinary(root, &pin.path)?;
    if fs::metadata(&path)?.len() != pin.bytes || cache.digest(&path)? != pin.sha256 {
        return Err(invalid());
    }
    Ok(path)
}
pub fn read_manifest(bundle: &Path, expected: &str) -> io::Result<Manifest> {
    let file = ordinary(bundle, "manifest.json")?;
    if expected.len() != 64
        || fs::metadata(&file)?.len() > 4 * 1024 * 1024
        || sha256(&file)? != expected
    {
        return Err(invalid());
    }
    let manifest: Manifest = serde_json::from_slice(&fs::read(file)?).map_err(|_| invalid())?;
    if manifest.schema != "kre-player-package-v1"
        || manifest
            .languages
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            != ["en", "ko", "vi"]
        || manifest.packs.is_empty()
        || manifest.packs.len() > 128
    {
        return Err(invalid());
    }
    for language in manifest.languages.values() {
        if language.encoding != "949x" || !language.files.iter().any(|entry| entry.path == "CA.exe")
        {
            return Err(invalid());
        }
        let mut paths = HashSet::new();
        for name in manifest
            .common
            .iter()
            .map(|e| &e.path)
            .chain(manifest.packs.iter().map(|p| &p.path))
            .chain(language.files.iter().map(|e| &e.path))
        {
            relative(name)?;
            if !paths.insert(name.to_lowercase()) {
                return Err(invalid());
            }
        }
    }
    Ok(manifest)
}
/// Return only the pinned bytes. Artwork is decorative; callers may fall back on any error.
pub fn launcher_art(bundle: &Path, expected: &str) -> io::Result<Option<Vec<u8>>> {
    const MAX_BYTES: u64 = 2 * 1024 * 1024;
    let Some(pin) = read_manifest(bundle, expected)?.launcher_art else {
        return Ok(None);
    };
    if pin.bytes == 0 || pin.bytes > MAX_BYTES {
        return Err(invalid());
    }
    let path = ordinary(bundle, &pin.path)?;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(pin.bytes + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != pin.bytes || digest_hex(&Sha256::digest(&bytes)) != pin.sha256 {
        return Err(invalid());
    }
    Ok(Some(bytes))
}

/// Return the pinned launcher animation layers, if the package carries them.
/// Animation is decorative, so malformed or absent layers are allowed to fall
/// back to the regular static launcher artwork by the caller.
pub fn launcher_layers(bundle: &Path, expected: &str) -> io::Result<Option<LauncherLayerBytes>> {
    const MAX_BYTES: u64 = 4 * 1024 * 1024;
    let Some(layers) = read_manifest(bundle, expected)?.launcher_layers else {
        return Ok(None);
    };
    let read = |pin: &Pin| -> io::Result<Vec<u8>> {
        if pin.bytes == 0 || pin.bytes > MAX_BYTES {
            return Err(invalid());
        }
        let path = ordinary(bundle, &pin.path)?;
        let mut bytes = Vec::new();
        File::open(path)?
            .take(pin.bytes + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 != pin.bytes || digest_hex(&Sha256::digest(&bytes)) != pin.sha256 {
            return Err(invalid());
        }
        Ok(bytes)
    };
    Ok(Some(LauncherLayerBytes {
        background: read(&layers.background)?,
        hair: read(&layers.hair)?,
        orb: read(&layers.orb)?,
    }))
}

fn destination(root: &Path, name: &str) -> io::Result<PathBuf> {
    let target = root.join(relative(name)?);
    fs::create_dir_all(target.parent().ok_or_else(invalid)?)?;
    Ok(target)
}
fn link_or_copy(source: &Path, destination: &Path) -> io::Result<()> {
    match fs::hard_link(source, destination) {
        Ok(()) => Ok(()),
        Err(_) => fs::copy(source, destination).map(|_| ()),
    }
}

fn rename_dir(source: &Path, destination: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        for attempt in 0..15 {
            match fs::rename(source, destination) {
                Ok(()) => return Ok(()),
                Err(err)
                    if attempt < 14
                        && (err.kind() == io::ErrorKind::PermissionDenied
                            || matches!(err.raw_os_error(), Some(5 | 32))) =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Err(err) => return Err(err),
            }
        }
        unreachable!()
    }
    #[cfg(not(windows))]
    {
        fs::rename(source, destination)
    }
}

pub fn install(bundle: &Path, expected: &str, target: &Path) -> io::Result<()> {
    let manifest = read_manifest(bundle, expected)?;
    // A failed or previous installation is never silently overwritten.
    fs::create_dir(target)?;
    let shared = target.join("shared");
    fs::create_dir(&shared)?;
    for pack in &manifest.packs {
        let path = destination(&shared, &pack.path)?;
        let mut output = File::create_new(&path)?;
        for part in &pack.parts {
            io::copy(&mut File::open(checked(bundle, part)?)?, &mut output)?;
        }
        output.sync_all()?;
        drop(output);
        if fs::metadata(&path)?.len() != pack.bytes || sha256(&path)? != pack.sha256 {
            return Err(invalid());
        }
    }
    for entry in &manifest.common {
        if runtime_log(&entry.path) {
            checked(bundle, &entry.payload)?;
            continue;
        }
        let path = destination(&shared, &entry.path)?;
        fs::copy(checked(bundle, &entry.payload)?, &path)?;
        checked(
            &shared,
            &Pin {
                path: entry.path.clone(),
                ..entry.payload.clone()
            },
        )?;
    }
    for (id, language) in &manifest.languages {
        let game = target.join(id);
        fs::create_dir(&game)?;
        for pack in &manifest.packs {
            link_or_copy(
                &shared.join(relative(&pack.path)?),
                &destination(&game, &pack.path)?,
            )?;
        }
        for entry in &manifest.common {
            let source = shared.join(relative(&entry.path)?);
            let output = destination(&game, &entry.path)?;
            if runtime_log(&entry.path) {
                File::create_new(output)?;
            } else if runtime_file(&entry.path) {
                fs::copy(source, output)?;
            } else {
                link_or_copy(&source, &output)?;
            }
        }
        for entry in &language.files {
            if runtime_log(&entry.path) {
                checked(bundle, &entry.payload)?;
                File::create_new(destination(&game, &entry.path)?)?;
                continue;
            }
            fs::copy(
                checked(bundle, &entry.payload)?,
                destination(&game, &entry.path)?,
            )?;
            checked(
                &game,
                &Pin {
                    path: entry.path.clone(),
                    ..entry.payload.clone()
                },
            )?;
        }
        normalize_game_tree(&game)?;
    }
    // Only a fully checked installation gets a completion marker.
    let mut receipt = File::create_new(target.join("installation.sha256"))?;
    writeln!(receipt, "{expected}")?;
    receipt.sync_all()
}
fn check_receipt(target: &Path, expected: &str) -> io::Result<()> {
    if fs::read_to_string(ordinary(target, "installation.sha256")?)?.trim() != expected {
        return Err(invalid());
    }
    Ok(())
}

fn verify_entry_cached(
    bundle: &Path,
    game: &Path,
    entry: &Entry,
    cache: &mut HashCache,
) -> io::Result<()> {
    if runtime_file(&entry.path) {
        checked_cached(bundle, &entry.payload, cache)?;
        managed_file(game, &entry.path, true)?;
    } else {
        checked_cached(
            game,
            &Pin {
                path: entry.path.clone(),
                bytes: entry.payload.bytes,
                sha256: entry.payload.sha256.clone(),
            },
            cache,
        )?;
    }
    Ok(())
}

fn verify_tree_cached(
    bundle: &Path,
    target: &Path,
    language: &str,
    manifest: &Manifest,
    cache: &mut HashCache,
) -> io::Result<()> {
    let selected = manifest.languages.get(language).ok_or_else(invalid)?;
    let game = target.join(language);
    for pack in &manifest.packs {
        checked_cached(
            &game,
            &Pin {
                path: pack.path.clone(),
                bytes: pack.bytes,
                sha256: pack.sha256.clone(),
            },
            cache,
        )?;
    }
    for entry in manifest.common.iter().chain(&selected.files) {
        verify_entry_cached(bundle, &game, entry, cache)?;
    }
    Ok(())
}

pub fn verify_install(bundle: &Path, expected: &str, target: &Path) -> io::Result<()> {
    let manifest = read_manifest(bundle, expected)?;
    check_receipt(target, expected)?;
    let mut cache = HashCache::new();
    for language in manifest.languages.keys() {
        verify_tree_cached(bundle, target, language, &manifest, &mut cache)?;
    }
    Ok(())
}

/// Hold this while the launcher starts or owns a game from the installation.
pub fn lock_installation(target: &Path) -> io::Result<File> {
    let name = target
        .file_name()
        .ok_or_else(invalid)?
        .to_str()
        .ok_or_else(invalid)?;
    let filename = format!(".{name}.kr-player.lock");
    let path = managed_file(target.parent().ok_or_else(invalid)?, &filename, true)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    lock.try_lock().map_err(io::Error::from)?;
    Ok(lock)
}

fn step_error(step: &str, err: io::Error) -> io::Error {
    io::Error::new(err.kind(), format!("{step}: {err}"))
}

fn preserve_repair_logs(previous: &Path, target: &Path) {
    const MAX_LOG_SIZE: u64 = 16 * 1024 * 1024;
    for language in ["vi", "en", "ko"] {
        let old = previous.join(language);
        if !fs::symlink_metadata(&old).is_ok_and(|meta| meta.is_dir() && !reparse(&meta)) {
            continue;
        }
        let Ok(entries) = fs::read_dir(old) else {
            continue;
        };
        let game = target.join(language);
        for entry in entries.flatten() {
            let source = entry.path();
            if !source
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("log"))
                || !fs::symlink_metadata(&source).is_ok_and(|meta| {
                    meta.is_file() && !reparse(&meta) && meta.len() <= MAX_LOG_SIZE
                })
            {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Ok(destination) = managed_file(&game, name, true) else {
                continue;
            };
            if let Ok(input) = File::open(source) {
                let mut options = OpenOptions::new();
                options.write(true);
                if runtime_log(name) {
                    options.create(true).truncate(true);
                } else {
                    // An old diagnostic must never replace a pinned game file.
                    options.create_new(true);
                }
                if let Ok(mut output) = options.open(destination) {
                    let _ = io::copy(&mut input.take(MAX_LOG_SIZE), &mut output);
                }
            }
        }
    }
}

/// Verify or install a bundle; on explicit repair replace only a managed
/// installation. Verify the replacement before swapping it in, then retain
/// eligible logs and discard the previous installation.
pub fn maintain_install(
    bundle: &Path,
    expected: &str,
    target: &Path,
    repair: bool,
) -> io::Result<bool> {
    let _lock = lock_installation(target).map_err(|err| step_error("lock", err))?;
    let existing = match fs::symlink_metadata(target) {
        Ok(_) => {
            if verify_install(bundle, expected, target).is_ok() {
                return Ok(false);
            }
            if !repair {
                return Err(invalid());
            }
            // Never move an arbitrary folder or a receipt for a different bundle.
            check_receipt(target, expected)?;
            true
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(step_error("stat_target", error)),
    };
    let parent = target.parent().ok_or_else(invalid)?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let workspace = parent.join(format!(".kr-player-{}-{nonce}", std::process::id()));
    fs::create_dir(&workspace).map_err(|err| step_error("create_workspace", err))?;
    let replacement = workspace.join("replacement");
    if let Err(err) = install(bundle, expected, &replacement)
        .map_err(|err| step_error("install", err))
        .and_then(|()| {
            verify_install(bundle, expected, &replacement).map_err(|err| step_error("verify", err))
        })
    {
        let _ = fs::remove_dir_all(&workspace);
        return Err(err);
    }

    if !existing {
        // Do not replace a directory that appeared while building.
        return match fs::symlink_metadata(target) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if let Err(err) = rename_dir(&replacement, target) {
                    let _ = fs::remove_dir_all(&workspace);
                    return Err(step_error("rename_new", err));
                }
                let _ = fs::remove_dir(&workspace);
                Ok(false)
            }
            _ => {
                let _ = fs::remove_dir_all(&workspace);
                Err(invalid())
            }
        };
    }

    if let Err(err) = check_receipt(target, expected) {
        let _ = fs::remove_dir_all(&workspace);
        return Err(err);
    }
    let previous = workspace.join("previous");
    if let Err(err) = rename_dir(target, &previous) {
        let _ = fs::remove_dir_all(&workspace);
        return Err(step_error("rename_previous", err));
    }
    if let Err(error) = rename_dir(&replacement, target) {
        if fs::symlink_metadata(target).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
            && rename_dir(&previous, target).is_ok()
        {
            let _ = fs::remove_dir_all(&workspace);
        }
        return Err(step_error("rename_replacement", error));
    }
    preserve_repair_logs(&previous, target);
    let _ = fs::remove_dir_all(&workspace);
    Ok(true)
}

pub fn verify_language(
    bundle: &Path,
    expected: &str,
    target: &Path,
    language: &str,
) -> io::Result<()> {
    let manifest = read_manifest(bundle, expected)?;
    check_receipt(target, expected)?;
    verify_tree_cached(bundle, target, language, &manifest, &mut HashCache::new())
}

#[derive(Clone, Copy, Debug)]
pub enum PreparationError {
    Integrity,
    WritableFiles,
}

/// Restore mutable settings and cache to verified inputs before starting the
/// client, while retaining the client's log. Change attributes without
/// replacing existing files or altering ACLs.
pub fn prepare_language(
    bundle: &Path,
    expected: &str,
    target: &Path,
    language: &str,
) -> Result<(), PreparationError> {
    let manifest = read_manifest(bundle, expected).map_err(|_| PreparationError::Integrity)?;
    check_receipt(target, expected).map_err(|_| PreparationError::Integrity)?;
    let mut cache = HashCache::new();
    verify_tree_cached(bundle, target, language, &manifest, &mut cache)
        .map_err(|_| PreparationError::Integrity)?;
    let selected = &manifest.languages[language];
    let game = target.join(language);
    for entry in manifest.common.iter().chain(&selected.files) {
        if runtime_file(&entry.path) {
            prepare_runtime_file(bundle, &game, entry)
                .map_err(|_| PreparationError::WritableFiles)?;
        }
    }
    Ok(())
}

fn prepare_runtime_file(bundle: &Path, game: &Path, entry: &Entry) -> io::Result<()> {
    let output = managed_file(game, &entry.path, true)?;
    let unchanged = match fs::symlink_metadata(&output) {
        Ok(metadata) => {
            make_writable(&output, &metadata)?;
            runtime_log(&entry.path)
                || (metadata.len() == entry.payload.bytes
                    && sha256(&output)? == entry.payload.sha256)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    let mut open = OpenOptions::new();
    open.write(true);
    if unchanged {
        open.open(output)?;
    } else if runtime_log(&entry.path) {
        // A legacy manifest can pin a log from the source installation. Its
        // contents do not describe the installed client.
        open.create_new(true).open(output)?;
    } else {
        let source = checked(bundle, &entry.payload)?;
        let mut writer = open.create(true).truncate(true).open(output)?;
        io::copy(&mut File::open(source)?, &mut writer)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_bundle(root: &Path) -> (PathBuf, String) {
        let bundle = root.join("bundle");
        fs::create_dir_all(&bundle).unwrap();
        let pin = |path: &str, data: &[u8]| {
            fs::write(bundle.join(path), data).unwrap();
            Pin {
                path: path.into(),
                bytes: data.len() as u64,
                sha256: digest_hex(&Sha256::digest(data)),
            }
        };
        let pack = pin("pack.part", b"test pack");
        let exe = pin("test-exe", b"test executable");
        let log = pin("test-log", b"source log must not be copied");
        let manifest = Manifest {
            schema: "kre-player-package-v1".into(),
            packs: vec![Pack {
                path: "pack.dat".into(),
                bytes: pack.bytes,
                sha256: pack.sha256.clone(),
                parts: vec![pack],
            }],
            common: vec![Entry {
                path: "CALog.log".into(),
                payload: log,
            }],
            languages: ["vi", "en", "ko"]
                .into_iter()
                .map(|id| {
                    (
                        id.into(),
                        Language {
                            encoding: "949x".into(),
                            images: String::new(),
                            files: vec![Entry {
                                path: "CA.exe".into(),
                                payload: exe.clone(),
                            }],
                        },
                    )
                })
                .collect(),
            limits: String::new(),
            launcher_art: None,
            launcher_layers: None,
            guide_images: BTreeMap::new(),
        };
        let bytes = serde_json::to_vec(&manifest).unwrap();
        fs::write(bundle.join("manifest.json"), &bytes).unwrap();
        (bundle, digest_hex(&Sha256::digest(&bytes)))
    }

    fn temp_install_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "kr-player-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    fn assert_no_repair_workspace(root: &Path) {
        let leftover: Vec<_> = fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| name.to_string_lossy().starts_with(".kr-player-"))
            .collect();
        assert!(leftover.is_empty(), "leftover workspaces: {leftover:?}");
    }

    #[test]
    fn repair_restores_game_and_keeps_only_eligible_logs() {
        let root = temp_install_root("repair");
        let (bundle, expected) = test_bundle(&root);
        let target = root.join("game");
        assert!(!maintain_install(&bundle, &expected, &target, false).unwrap());
        fs::remove_file(target.join("vi/pack.dat")).unwrap();
        for lang in ["vi", "en", "ko"] {
            fs::write(target.join(lang).join("CALog.log"), lang).unwrap();
        }
        fs::write(target.join("vi/extra.LOG"), b"additional log").unwrap();
        fs::write(target.join("vi/unrelated.txt"), b"not a log").unwrap();
        File::create_new(target.join("vi/oversize.log"))
            .unwrap()
            .set_len(16 * 1024 * 1024 + 1)
            .unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(target.join("vi/CALog.log"), target.join("vi/link.log"))
            .unwrap();
        assert!(verify_install(&bundle, &expected, &target).is_err());
        let lock = lock_installation(&target).unwrap();
        assert!(maintain_install(&bundle, &expected, &target, true).is_err());
        drop(lock);
        assert!(maintain_install(&bundle, &expected, &target, false).is_err());
        let unrelated = root.join("unrelated");
        fs::create_dir(&unrelated).unwrap();
        assert!(maintain_install(&bundle, &expected, &unrelated, true).is_err());
        assert!(unrelated.is_dir());
        assert!(maintain_install(&bundle, &expected, &target, true).unwrap());
        verify_install(&bundle, &expected, &target).unwrap();
        for lang in ["vi", "en", "ko"] {
            assert_eq!(
                fs::read_to_string(target.join(lang).join("CALog.log")).unwrap(),
                lang
            );
        }
        assert_eq!(
            fs::read(target.join("vi/extra.LOG")).unwrap(),
            b"additional log"
        );
        for name in ["oversize.log", "unrelated.txt", "link.log"] {
            assert!(fs::symlink_metadata(target.join("vi").join(name)).is_err());
        }
        assert_no_repair_workspace(&root);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn installs_and_repairs_under_a_vietnamese_path_with_spaces() {
        let root = temp_install_root("unicode");
        let base = root.join("Thư mục LANBoom Tiếng Việt");
        let (bundle, expected) = test_bundle(&base);
        let target = base.join("Trò chơi");
        assert!(!maintain_install(&bundle, &expected, &target, false).unwrap());
        verify_install(&bundle, &expected, &target).unwrap();
        fs::remove_file(target.join("ko/CA.exe")).unwrap();
        assert!(maintain_install(&bundle, &expected, &target, true).unwrap());
        verify_install(&bundle, &expected, &target).unwrap();
        assert_no_repair_workspace(&base);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn link_or_copy_copies_file_contents() {
        let root = std::env::temp_dir().join(format!(
            "kr-player-loc-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&root).unwrap();
        let src = root.join("src.bin");
        let dst = root.join("dst.bin");
        fs::write(&src, b"boom-payload").unwrap();
        link_or_copy(&src, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"boom-payload");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn maintain_install_cleans_workspace_on_failure() {
        let root = std::env::temp_dir().join(format!(
            "kr-player-clean-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let bundle = root.join("bundle");
        fs::create_dir_all(&bundle).unwrap();
        let target = root.join("game");
        let result = maintain_install(&bundle, &"0".repeat(64), &target, false);
        assert!(result.is_err());
        assert_no_repair_workspace(&root);
        fs::remove_dir_all(root).unwrap();
    }
}
