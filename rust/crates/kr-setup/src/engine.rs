//! Cross-platform installer, SHA-256 verifier, upgrade preserver, and clean uninstaller.
use crate::{
    platform::{
        ShortcutSpec, UninstallEntrySpec, create_shortcuts, default_server_state_dir,
        is_file_locked, register_uri_scheme, remove_shortcuts, remove_uninstall_entry,
        remove_uri_scheme, schedule_self_delete, write_uninstall_entry,
    },
    strings::CopyKey,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt, fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

pub const SETUP_EXE_NAME: &str = "LANBoom-Setup.exe";
pub const CLIENT_RECEIPT: &str = ".lanboom-install.json";
pub const SERVER_RECEIPT: &str = ".boomserver-install.json";

pub fn server_uninstaller_dir(server_dir: &Path) -> PathBuf {
    let name = server_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("BoomServer");
    let helper_name = format!("{name}-Uninstaller");
    match server_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(parent) => parent.join(helper_name),
        None => server_dir.with_file_name(helper_name),
    }
}

pub fn read_receipt_install_dir(receipt_path: &Path) -> Option<PathBuf> {
    let bytes = fs::read(receipt_path).ok()?;
    let receipt: InstallReceipt = serde_json::from_slice(&bytes).ok()?;
    (!receipt.install_dir.is_empty()).then(|| PathBuf::from(receipt.install_dir))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    CopyClient,
    VerifyClient,
    CopyServer,
    VerifyServer,
    Finalize,
}

impl Phase {
    pub const fn copy_key(self) -> CopyKey {
        match self {
            Self::CopyClient => CopyKey::PhaseCopyClient,
            Self::VerifyClient => CopyKey::PhaseVerifyClient,
            Self::CopyServer => CopyKey::PhaseCopyServer,
            Self::VerifyServer => CopyKey::PhaseVerifyServer,
            Self::Finalize => CopyKey::PhaseFinalize,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub phase: Phase,
    pub fraction: f32,
    pub done_files: usize,
    pub total_files: usize,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupError {
    EmptyPath,
    SameOrNestedDirs,
    MissingPayload(String),
    AppRunning,
    VerifyFailed(String),
    Io(String),
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPath => f.write_str("destination path is empty"),
            Self::SameOrNestedDirs => {
                f.write_str("LANBoom and BoomServer folders must be separate and not nested")
            }
            Self::MissingPayload(detail) => write!(f, "missing payload: {detail}"),
            Self::AppRunning => f.write_str("target application process is running"),
            Self::VerifyFailed(detail) => write!(f, "SHA-256 verification failed: {detail}"),
            Self::Io(detail) => f.write_str(detail),
        }
    }
}

impl From<io::Error> for SetupError {
    fn from(err: io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

#[derive(Clone, Debug)]
pub struct InstallPlan {
    pub source_root: PathBuf,
    pub self_exe: PathBuf,
    pub client_dir: PathBuf,
    pub install_server: bool,
    pub server_dir: PathBuf,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
    pub write_os_integration: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallOutcome {
    pub client_dir: PathBuf,
    pub client_exe: PathBuf,
    pub client_verified_files: usize,
    pub server_dir: Option<PathBuf>,
    pub server_exe: Option<PathBuf>,
    pub server_verified_files: usize,
}

#[derive(Debug, Deserialize)]
struct LauncherJson {
    manifest_sha256: String,
    file_hashes: BTreeMap<String, FilePin>,
}

#[derive(Debug, Deserialize)]
struct FilePin {
    bytes: u64,
    sha256: String,
}

#[derive(Debug, Deserialize)]
struct ServerManifest {
    self_host: bool,
    files: Vec<ServerFileRow>,
}

#[derive(Debug, Deserialize)]
struct ServerFileRow {
    path: String,
    bytes: u64,
    sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct InstallReceipt {
    schema: String,
    install_dir: String,
    exe_name: String,
    link_name: String,
    desktop_shortcut: bool,
    start_menu_shortcut: bool,
}

#[derive(Clone, Debug)]
pub struct UninstallOutcome {
    pub removed_files: usize,
    pub kept_state: bool,
    pub deferred_self_exe: Option<(PathBuf, PathBuf, bool)>,
}

pub fn discover_source_root(self_exe: &Path) -> Option<PathBuf> {
    let parent = self_exe.parent()?;
    payload_looks_ready(parent).then(|| parent.to_path_buf())
}

pub fn payload_looks_ready(source_root: &Path) -> bool {
    source_root.join("LANBoom").join("LANBoom.exe").is_file()
        && source_root
            .join("LANBoom")
            .join("data")
            .join("launcher.json")
            .is_file()
}

pub fn server_payload_ready(source_root: &Path) -> bool {
    let srv = source_root.join("BoomServer");
    srv.join("BoomServer.exe").is_file()
        && srv.join("manifest.json").is_file()
        && srv.join("manifest.sha256").is_file()
}

pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            _ => out.push(comp.as_os_str()),
        }
    }
    out
}

fn path_key(path: &Path) -> String {
    let norm = normalize_lexical(path);
    if cfg!(windows) {
        norm.to_string_lossy().to_lowercase()
    } else {
        norm.to_string_lossy().into_owned()
    }
}

pub fn paths_overlap(a: &Path, b: &Path) -> bool {
    let na = normalize_lexical(a);
    let nb = normalize_lexical(b);
    let ka = path_key(&na);
    let kb = path_key(&nb);
    if ka == kb {
        return true;
    }
    let ka_slash = format!("{}{}", ka.trim_end_matches(['\\', '/']), '/');
    let kb_slash = format!("{}{}", kb.trim_end_matches(['\\', '/']), '/');
    let ka_win = ka_slash.replace('\\', "/");
    let kb_win = kb_slash.replace('\\', "/");
    let ka_plain = ka.replace('\\', "/");
    let kb_plain = kb.replace('\\', "/");
    ka_plain.starts_with(&kb_win) || kb_plain.starts_with(&ka_win)
}

pub fn sha256_file(path: &Path) -> io::Result<(u64, String)> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    Ok((total, hex))
}

fn validate_rel_path(rel: &str) -> Result<PathBuf, SetupError> {
    if rel.is_empty() {
        return Err(SetupError::VerifyFailed("empty relative path".into()));
    }
    let p = Path::new(rel);
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            _ => {
                return Err(SetupError::VerifyFailed(format!(
                    "unsafe relative path: {rel}"
                )));
            }
        }
    }
    Ok(out)
}

fn collect_files(root: &Path) -> Result<Vec<(PathBuf, u64)>, SetupError> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let dir = if rel.as_os_str().is_empty() {
            root.to_path_buf()
        } else {
            root.join(&rel)
        };
        let mut entries: Vec<_> = fs::read_dir(&dir)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let meta = fs::symlink_metadata(entry.path())?;
            if meta.file_type().is_symlink() {
                return Err(SetupError::VerifyFailed(format!(
                    "unexpected symlink in payload: {}",
                    entry.path().display()
                )));
            }
            let child_rel = rel.join(entry.file_name());
            if meta.is_dir() {
                stack.push(child_rel);
            } else if meta.is_file() {
                out.push((child_rel, meta.len()));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn clear_readonly(path: &Path) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            fs::set_permissions(path, perms)?;
        }
    }
    Ok(())
}

fn copy_one_file(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    clear_readonly(dst)?;
    fs::copy(src, dst)?;
    Ok(())
}

fn verify_pinned_file(
    root: &Path,
    rel: &str,
    expected_bytes: u64,
    expected_sha256: &str,
) -> Result<(), SetupError> {
    let rel_path = validate_rel_path(rel)?;
    let full = root.join(&rel_path);
    if !full.is_file() {
        return Err(SetupError::VerifyFailed(format!("missing file: {rel}")));
    }
    let (actual_bytes, actual_sha256) = sha256_file(&full)?;
    if actual_bytes != expected_bytes || actual_sha256 != expected_sha256 {
        return Err(SetupError::VerifyFailed(format!(
            "checksum mismatch for {rel}: expected {expected_sha256} ({expected_bytes} B), got {actual_sha256} ({actual_bytes} B)"
        )));
    }
    Ok(())
}

fn check_locks(dir: &Path, names: &[&str]) -> Result<(), SetupError> {
    for name in names {
        let candidate = dir.join(name);
        if is_file_locked(&candidate) {
            return Err(SetupError::AppRunning);
        }
    }
    Ok(())
}

fn same_existing_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => path_key(a) == path_key(b),
    }
}

fn stage_self_uninstaller(self_exe: &Path, target_dir: &Path) -> io::Result<PathBuf> {
    let dest = target_dir.join(SETUP_EXE_NAME);
    if self_exe.is_file() && !same_existing_file(self_exe, &dest) {
        copy_one_file(self_exe, &dest)?;
    }
    Ok(dest)
}

fn verify_client_dir(
    client_src: &Path,
    client_dst: &Path,
    mut report: impl FnMut(usize, String),
) -> Result<usize, SetupError> {
    let src_launcher = client_src.join("data").join("launcher.json");
    let dst_launcher = client_dst.join("data").join("launcher.json");
    let (src_lbytes, src_lhash) = sha256_file(&src_launcher)?;
    verify_pinned_file(client_dst, "data/launcher.json", src_lbytes, &src_lhash)?;

    let raw = fs::read(&dst_launcher)?;
    let parsed: LauncherJson = serde_json::from_slice(&raw)
        .map_err(|e| SetupError::VerifyFailed(format!("invalid launcher.json: {e}")))?;

    let dst_manifest = client_dst.join("data").join("manifest.json");
    if !dst_manifest.is_file() {
        return Err(SetupError::VerifyFailed(
            "missing data/manifest.json".into(),
        ));
    }
    let (_, actual_mhash) = sha256_file(&dst_manifest)?;
    if actual_mhash != parsed.manifest_sha256 {
        return Err(SetupError::VerifyFailed(
            "data/manifest.json does not match launcher manifest_sha256".into(),
        ));
    }

    if !parsed.file_hashes.contains_key("LANBoom.exe") {
        return Err(SetupError::VerifyFailed(
            "launcher.json missing LANBoom.exe hash".into(),
        ));
    }

    let mut verified = 1usize; // data/launcher.json
    for (idx, (rel, pin)) in parsed.file_hashes.iter().enumerate() {
        verify_pinned_file(client_dst, rel, pin.bytes, &pin.sha256)?;
        verified += 1;
        if idx % 25 == 0 || idx + 1 == parsed.file_hashes.len() {
            report(idx + 1, rel.clone());
        }
    }
    Ok(verified)
}

fn verify_server_dir(
    server_src: &Path,
    server_dst: &Path,
    mut report: impl FnMut(usize, String),
) -> Result<usize, SetupError> {
    let expected_sidecar = fs::read_to_string(server_src.join("manifest.sha256"))?
        .trim()
        .to_owned();
    let (src_shabytes, src_shahash) = sha256_file(&server_src.join("manifest.sha256"))?;
    verify_pinned_file(server_dst, "manifest.sha256", src_shabytes, &src_shahash)?;

    let dst_manifest = server_dst.join("manifest.json");
    let (_, actual_manifest_hash) = sha256_file(&dst_manifest)?;
    if actual_manifest_hash != expected_sidecar {
        return Err(SetupError::VerifyFailed(
            "BoomServer manifest.json does not match manifest.sha256".into(),
        ));
    }

    let manifest: ServerManifest = serde_json::from_slice(&fs::read(&dst_manifest)?)
        .map_err(|e| SetupError::VerifyFailed(format!("invalid BoomServer manifest.json: {e}")))?;
    if !manifest.self_host {
        return Err(SetupError::VerifyFailed(
            "BoomServer manifest missing self_host=true".into(),
        ));
    }
    if !server_dst.join("BoomServer.exe").is_file() {
        return Err(SetupError::VerifyFailed("missing BoomServer.exe".into()));
    }

    let mut verified = 2usize; // manifest.sha256 + manifest.json
    for (idx, row) in manifest.files.iter().enumerate() {
        verify_pinned_file(server_dst, &row.path, row.bytes, &row.sha256)?;
        verified += 1;
        if idx % 15 == 0 || idx + 1 == manifest.files.len() {
            report(idx + 1, row.path.clone());
        }
    }
    Ok(verified)
}

pub fn install_blocking(
    plan: &InstallPlan,
    mut on_progress: impl FnMut(Progress),
) -> Result<InstallOutcome, SetupError> {
    if plan.client_dir.as_os_str().is_empty()
        || (plan.install_server && plan.server_dir.as_os_str().is_empty())
    {
        return Err(SetupError::EmptyPath);
    }
    if plan.install_server {
        let uninstaller_dir = server_uninstaller_dir(&plan.server_dir);
        if paths_overlap(&plan.client_dir, &plan.server_dir)
            || paths_overlap(&plan.client_dir, &uninstaller_dir)
        {
            return Err(SetupError::SameOrNestedDirs);
        }
        if plan.write_os_integration
            && let Some(state_dir) = default_server_state_dir()
            && (paths_overlap(&plan.server_dir, &state_dir)
                || paths_overlap(&uninstaller_dir, &state_dir))
        {
            return Err(SetupError::SameOrNestedDirs);
        }
    }
    if !payload_looks_ready(&plan.source_root) {
        return Err(SetupError::MissingPayload("LANBoom/".into()));
    }
    if plan.install_server && !server_payload_ready(&plan.source_root) {
        return Err(SetupError::MissingPayload("BoomServer/".into()));
    }

    check_locks(
        &plan.client_dir,
        &[
            "LANBoom.exe",
            "data/payload/CA.exe",
            "data/friends-server/bin/kr-service.exe",
        ],
    )?;
    if plan.install_server {
        check_locks(
            &plan.server_dir,
            &[
                "BoomServer.exe",
                "bin/boom-server.exe",
                "bin/kr-service.exe",
            ],
        )?;
    }

    let client_src = plan.source_root.join("LANBoom");
    let server_src = plan.source_root.join("BoomServer");
    let client_files = collect_files(&client_src)?;
    let server_files = if plan.install_server {
        collect_files(&server_src)?
    } else {
        Vec::new()
    };

    let total_steps = (client_files.len() * 2 + server_files.len() * 2 + 1).max(1);
    let mut done = 0usize;

    // 1. Copy client files (preserving any existing `state/` directory)
    fs::create_dir_all(&plan.client_dir)?;
    let mut client_bytes = 0u64;
    for (idx, (rel, size)) in client_files.iter().enumerate() {
        let rel_str = rel.to_string_lossy();
        if rel_str == "state" || rel_str.starts_with("state/") || rel_str.starts_with("state\\") {
            done += 1;
            continue;
        }
        copy_one_file(&client_src.join(rel), &plan.client_dir.join(rel))?;
        client_bytes += *size;
        done += 1;
        if idx % 20 == 0 || idx + 1 == client_files.len() {
            on_progress(Progress {
                phase: Phase::CopyClient,
                fraction: (done as f32 / total_steps as f32).min(0.99),
                done_files: idx + 1,
                total_files: client_files.len(),
                detail: rel_str.into_owned(),
            });
        }
    }

    // 2. Verify client files via SHA-256
    let client_base_done = done;
    let client_verified_files =
        verify_client_dir(&client_src, &plan.client_dir, |count, detail| {
            let cur = client_base_done + count;
            on_progress(Progress {
                phase: Phase::VerifyClient,
                fraction: (cur as f32 / total_steps as f32).min(0.99),
                done_files: count,
                total_files: client_files.len(),
                detail,
            });
        })?;
    done = client_base_done + client_files.len();

    // 3. Optionally copy & verify BoomServer into separate directory, preserving existing `state/`
    let mut server_bytes = 0u64;
    let mut server_verified_files = 0usize;
    if plan.install_server {
        fs::create_dir_all(&plan.server_dir)?;
        for (idx, (rel, size)) in server_files.iter().enumerate() {
            let rel_str = rel.to_string_lossy();
            if rel_str == "state" || rel_str.starts_with("state/") || rel_str.starts_with("state\\")
            {
                done += 1;
                continue;
            }
            copy_one_file(&server_src.join(rel), &plan.server_dir.join(rel))?;
            server_bytes += *size;
            done += 1;
            if idx % 10 == 0 || idx + 1 == server_files.len() {
                on_progress(Progress {
                    phase: Phase::CopyServer,
                    fraction: (done as f32 / total_steps as f32).min(0.99),
                    done_files: idx + 1,
                    total_files: server_files.len(),
                    detail: rel_str.into_owned(),
                });
            }
        }
        let srv_base_done = done;
        server_verified_files =
            verify_server_dir(&server_src, &plan.server_dir, |count, detail| {
                let cur = srv_base_done + count;
                on_progress(Progress {
                    phase: Phase::VerifyServer,
                    fraction: (cur as f32 / total_steps as f32).min(0.99),
                    done_files: count,
                    total_files: server_files.len(),
                    detail,
                });
            })?;
    }

    // 4. Finalize uninstaller copy, receipts, shortcuts, HKCU Uninstall registry entries
    on_progress(Progress {
        phase: Phase::Finalize,
        fraction: 0.96,
        done_files: total_steps.saturating_sub(1),
        total_files: total_steps,
        detail: SETUP_EXE_NAME.to_owned(),
    });

    let client_exe = plan.client_dir.join("LANBoom.exe");
    let setup_in_client = stage_self_uninstaller(&plan.self_exe, &plan.client_dir)?;
    let client_receipt = InstallReceipt {
        schema: "kre-install-receipt-v1".into(),
        install_dir: plan.client_dir.to_string_lossy().into_owned(),
        exe_name: "LANBoom.exe".into(),
        link_name: "LANBoom".into(),
        desktop_shortcut: plan.desktop_shortcut,
        start_menu_shortcut: plan.start_menu_shortcut,
    };
    fs::write(
        plan.client_dir.join(CLIENT_RECEIPT),
        serde_json::to_vec_pretty(&client_receipt).map_err(io::Error::other)?,
    )?;

    if plan.write_os_integration {
        create_shortcuts(&ShortcutSpec {
            link_name: "LANBoom".into(),
            target_exe: client_exe.clone(),
            working_dir: plan.client_dir.clone(),
            icon_exe: client_exe.clone(),
            desktop: plan.desktop_shortcut,
            start_menu: plan.start_menu_shortcut,
        })?;
        write_uninstall_entry(&UninstallEntrySpec {
            key_name: "LANBoom".into(),
            display_name: "LANBoom".into(),
            display_version: "1.0.0".into(),
            publisher: "LANBoom Community".into(),
            install_location: plan.client_dir.clone(),
            display_icon_exe: client_exe.clone(),
            setup_exe_in_install: setup_in_client,
            uninstall_flag: "--uninstall".into(),
            estimated_size_kb: ((client_bytes / 1024).max(1)).min(u64::from(u32::MAX)) as u32,
        })?;
        register_uri_scheme("lanboom", &client_exe)?;
    }

    let (server_dir_out, server_exe_out) = if plan.install_server {
        let srv_exe = plan.server_dir.join("BoomServer.exe");
        let srv_uninstaller_dir = server_uninstaller_dir(&plan.server_dir);
        fs::create_dir_all(&srv_uninstaller_dir)?;
        let setup_in_server = stage_self_uninstaller(&plan.self_exe, &srv_uninstaller_dir)?;
        let srv_receipt = InstallReceipt {
            schema: "kre-install-receipt-v1".into(),
            install_dir: plan.server_dir.to_string_lossy().into_owned(),
            exe_name: "BoomServer.exe".into(),
            link_name: "BoomServer".into(),
            desktop_shortcut: plan.desktop_shortcut,
            start_menu_shortcut: plan.start_menu_shortcut,
        };
        fs::write(
            srv_uninstaller_dir.join(SERVER_RECEIPT),
            serde_json::to_vec_pretty(&srv_receipt).map_err(io::Error::other)?,
        )?;
        if plan.write_os_integration {
            create_shortcuts(&ShortcutSpec {
                link_name: "BoomServer".into(),
                target_exe: srv_exe.clone(),
                working_dir: plan.server_dir.clone(),
                icon_exe: srv_exe.clone(),
                desktop: plan.desktop_shortcut,
                start_menu: plan.start_menu_shortcut,
            })?;
            write_uninstall_entry(&UninstallEntrySpec {
                key_name: "BoomServer".into(),
                display_name: "BoomServer".into(),
                display_version: "1.0.0".into(),
                publisher: "LANBoom Community".into(),
                install_location: plan.server_dir.clone(),
                display_icon_exe: srv_exe.clone(),
                setup_exe_in_install: setup_in_server,
                uninstall_flag: "--uninstall-server".into(),
                estimated_size_kb: ((server_bytes / 1024).max(1)).min(u64::from(u32::MAX)) as u32,
            })?;
        }
        (Some(plan.server_dir.clone()), Some(srv_exe))
    } else {
        (None, None)
    };

    on_progress(Progress {
        phase: Phase::Finalize,
        fraction: 1.0,
        done_files: total_steps,
        total_files: total_steps,
        detail: String::new(),
    });

    Ok(InstallOutcome {
        client_dir: plan.client_dir.clone(),
        client_exe,
        client_verified_files,
        server_dir: server_dir_out,
        server_exe: server_exe_out,
        server_verified_files,
    })
}

fn remove_tree_except(
    dir: &Path,
    skip_running_exe: Option<&Path>,
    skip_state_dir: bool,
) -> io::Result<(usize, bool)> {
    if !dir.exists() {
        return Ok((0, false));
    }
    let mut removed = 0usize;
    let mut kept_any = false;
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            clear_readonly(&path)?;
            if fs::remove_file(&path).is_err() {
                let _ = fs::remove_dir(&path);
            }
            removed += 1;
            continue;
        }
        if meta.is_dir() {
            if skip_state_dir && entry.file_name() == "state" {
                kept_any = true;
                continue;
            }
            let (child_removed, child_kept) = remove_tree_except(&path, skip_running_exe, false)?;
            removed += child_removed;
            if child_kept {
                kept_any = true;
            } else {
                clear_readonly(&path)?;
                fs::remove_dir(&path)?;
            }
        } else if let Some(self_exe) = skip_running_exe
            && same_existing_file(&path, self_exe)
        {
            kept_any = true;
        } else {
            clear_readonly(&path)?;
            fs::remove_file(&path)?;
            removed += 1;
        }
    }
    Ok((removed, kept_any))
}

pub fn uninstall_client(
    client_dir: &Path,
    self_exe: &Path,
    write_os_integration: bool,
) -> Result<UninstallOutcome, SetupError> {
    if client_dir.as_os_str().is_empty() {
        return Err(SetupError::EmptyPath);
    }
    check_locks(
        client_dir,
        &[
            "LANBoom.exe",
            "data/payload/CA.exe",
            "data/friends-server/bin/kr-service.exe",
        ],
    )?;

    if write_os_integration {
        let _ = remove_shortcuts("LANBoom");
        let _ = remove_uri_scheme("lanboom");
        remove_uninstall_entry("LANBoom")?;
    }

    let running_in_target = cfg!(windows)
        && self_exe.is_file()
        && client_dir.exists()
        && normalize_lexical(self_exe).starts_with(normalize_lexical(client_dir));
    let skip_exe = running_in_target.then_some(self_exe);

    let mut deferred_self_exe = None;
    let removed_files = if client_dir.exists() {
        let (removed, kept_any) = remove_tree_except(client_dir, skip_exe, false)?;
        if !kept_any {
            clear_readonly(client_dir)?;
            fs::remove_dir(client_dir)?;
        } else if running_in_target {
            deferred_self_exe = Some((self_exe.to_path_buf(), client_dir.to_path_buf(), false));
        }
        removed
    } else {
        0
    };

    Ok(UninstallOutcome {
        removed_files,
        kept_state: false,
        deferred_self_exe,
    })
}

pub fn uninstall_server(
    server_dir: &Path,
    self_exe: &Path,
    keep_state: bool,
    write_os_integration: bool,
) -> Result<UninstallOutcome, SetupError> {
    let extra_state_dir = if write_os_integration {
        default_server_state_dir()
    } else {
        None
    };
    uninstall_server_with_state_dir(
        server_dir,
        self_exe,
        keep_state,
        write_os_integration,
        extra_state_dir.as_deref(),
    )
}

pub(crate) fn uninstall_server_with_state_dir(
    server_dir: &Path,
    self_exe: &Path,
    keep_state: bool,
    write_os_integration: bool,
    extra_state_dir: Option<&Path>,
) -> Result<UninstallOutcome, SetupError> {
    if server_dir.as_os_str().is_empty() {
        return Err(SetupError::EmptyPath);
    }
    check_locks(
        server_dir,
        &[
            "BoomServer.exe",
            "bin/boom-server.exe",
            "bin/kr-service.exe",
        ],
    )?;

    if write_os_integration {
        let _ = remove_shortcuts("BoomServer");
        remove_uninstall_entry("BoomServer")?;
    }

    let running_in_target = cfg!(windows)
        && self_exe.is_file()
        && server_dir.exists()
        && normalize_lexical(self_exe).starts_with(normalize_lexical(server_dir));
    let skip_exe = running_in_target.then_some(self_exe);

    let mut deferred_self_exe = None;
    let mut removed_files = if server_dir.exists() {
        let (removed, kept_any) = remove_tree_except(server_dir, skip_exe, keep_state)?;
        if !kept_any {
            clear_readonly(server_dir)?;
            fs::remove_dir(server_dir)?;
        } else if running_in_target {
            deferred_self_exe =
                Some((self_exe.to_path_buf(), server_dir.to_path_buf(), keep_state));
        }
        removed
    } else {
        0
    };

    if !keep_state
        && let Some(state_dir) = extra_state_dir
        && state_dir.exists()
        && !paths_overlap(server_dir, state_dir)
    {
        let (state_removed, state_kept) = remove_tree_except(state_dir, skip_exe, false)?;
        removed_files += state_removed;
        if !state_kept {
            clear_readonly(state_dir)?;
            fs::remove_dir(state_dir)?;
        }
    }

    let uninstaller_dir = server_uninstaller_dir(server_dir);
    if uninstaller_dir.exists() && !paths_overlap(server_dir, &uninstaller_dir) {
        let running_in_uninstaller = cfg!(windows)
            && self_exe.is_file()
            && normalize_lexical(self_exe).starts_with(normalize_lexical(&uninstaller_dir));
        let (uninstaller_removed, uninstaller_kept_any) = remove_tree_except(
            &uninstaller_dir,
            running_in_uninstaller.then_some(self_exe),
            false,
        )?;
        removed_files += uninstaller_removed;
        if !uninstaller_kept_any {
            clear_readonly(&uninstaller_dir)?;
            fs::remove_dir(&uninstaller_dir)?;
        } else if running_in_uninstaller {
            deferred_self_exe = Some((self_exe.to_path_buf(), uninstaller_dir, false));
        }
    }

    Ok(UninstallOutcome {
        removed_files,
        kept_state: keep_state,
        deferred_self_exe,
    })
}

pub fn trigger_deferred_self_delete(outcome: &UninstallOutcome) {
    if let Some((ref exe, ref dir, keep_dir_if_nonempty)) = outcome.deferred_self_exe {
        schedule_self_delete(exe, dir, keep_dir_if_nonempty);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "kr-setup-test-{label}-{}-{stamp}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("mkdir temp");
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = remove_tree_except(&self.0, None, false);
            let _ = fs::remove_dir(&self.0);
        }
    }

    fn write_fixture_payload(root: &Path, with_server: bool) {
        let client = root.join("LANBoom");
        fs::create_dir_all(client.join("data").join("payload")).expect("client dirs");
        let exe_bytes = b"MZ-LANBOOM-FIXTURE";
        let game_bytes = b"CA-GAME-FIXTURE";
        let man_bytes = br#"{"schema":"kre-player-package-v1"}"#;
        fs::write(client.join("LANBoom.exe"), exe_bytes).expect("exe");
        fs::write(client.join("data/payload/CA.exe"), game_bytes).expect("ca");
        fs::write(client.join("data/manifest.json"), man_bytes).expect("man");

        let man_hash = sha256_file(&client.join("data/manifest.json")).unwrap().1;
        let exe_pin = sha256_file(&client.join("LANBoom.exe")).unwrap();
        let game_pin = sha256_file(&client.join("data/payload/CA.exe")).unwrap();
        let launcher_json = serde_json::json!({
            "manifest_sha256": man_hash,
            "file_hashes": {
                "LANBoom.exe": { "bytes": exe_pin.0, "sha256": exe_pin.1 },
                "data/manifest.json": { "bytes": man_bytes.len(), "sha256": man_hash },
                "data/payload/CA.exe": { "bytes": game_pin.0, "sha256": game_pin.1 }
            }
        });
        fs::write(
            client.join("data/launcher.json"),
            serde_json::to_vec_pretty(&launcher_json).unwrap(),
        )
        .expect("launcher json");

        if with_server {
            let srv = root.join("BoomServer");
            fs::create_dir_all(srv.join("pack-data")).expect("srv dirs");
            fs::write(srv.join("BoomServer.exe"), b"MZ-BOOMSERVER-FIXTURE").expect("srv exe");
            fs::write(srv.join("pack-data/g1.json"), br#"{"ok":true}"#).expect("pack");
            let srv_pin = sha256_file(&srv.join("BoomServer.exe")).unwrap();
            let g1_pin = sha256_file(&srv.join("pack-data/g1.json")).unwrap();
            let srv_manifest = serde_json::json!({
                "schema": "kre-rust-service-package-v1",
                "self_host": true,
                "files": [
                    { "path": "BoomServer.exe", "bytes": srv_pin.0, "sha256": srv_pin.1 },
                    { "path": "pack-data/g1.json", "bytes": g1_pin.0, "sha256": g1_pin.1 }
                ]
            });
            fs::write(
                srv.join("manifest.json"),
                serde_json::to_vec_pretty(&srv_manifest).unwrap(),
            )
            .expect("srv man");
            let sidecar = sha256_file(&srv.join("manifest.json")).unwrap().1;
            fs::write(srv.join("manifest.sha256"), format!("{sidecar}\n")).expect("sidecar");
        }
    }

    #[test]
    fn install_client_and_server_unicode_preserves_state_and_uninstalls_cleanly() {
        let tmp = TempDir::new("unicode-e6");
        let src = tmp.path().join("Gói cài đặt Tiếng Việt 한국어");
        write_fixture_payload(&src, true);
        let setup_exe = src.join(SETUP_EXE_NAME);
        fs::write(&setup_exe, b"MZ-SETUP").unwrap();

        let client_dst = tmp.path().join("Người dùng").join("LANBoom");
        let server_dst = tmp.path().join("Người dùng").join("BoomServer");

        // Pre-populate existing BoomServer state DB and readonly file to test upgrade preservation.
        fs::create_dir_all(server_dst.join("state")).unwrap();
        fs::write(server_dst.join("state/boom.sqlite3"), b"KEEP-ME").unwrap();
        fs::create_dir_all(server_dst.join("pack-data")).unwrap();
        fs::write(server_dst.join("pack-data/g1.json"), b"old-ro").unwrap();
        let mut perms = fs::metadata(server_dst.join("pack-data/g1.json"))
            .unwrap()
            .permissions();
        perms.set_readonly(true);
        fs::set_permissions(server_dst.join("pack-data/g1.json"), perms).unwrap();

        let plan = InstallPlan {
            source_root: src.clone(),
            self_exe: setup_exe.clone(),
            client_dir: client_dst.clone(),
            install_server: true,
            server_dir: server_dst.clone(),
            desktop_shortcut: true,
            start_menu_shortcut: true,
            write_os_integration: false,
        };
        let mut saw_100 = false;
        let out = install_blocking(&plan, |p| {
            if (p.fraction - 1.0).abs() < f32::EPSILON {
                saw_100 = true;
            }
        })
        .expect("install succeeds");
        assert!(saw_100);
        assert_eq!(out.client_verified_files, 4);
        assert_eq!(out.server_verified_files, 4);
        assert_eq!(
            fs::read(server_dst.join("state/boom.sqlite3")).unwrap(),
            b"KEEP-ME"
        );
        assert!(client_dst.join(SETUP_EXE_NAME).is_file());
        let srv_uninstaller = server_uninstaller_dir(&server_dst);
        assert!(!server_dst.join(SETUP_EXE_NAME).exists());
        assert!(!server_dst.join(SERVER_RECEIPT).exists());
        assert!(srv_uninstaller.join(SETUP_EXE_NAME).is_file());
        assert_eq!(
            read_receipt_install_dir(&srv_uninstaller.join(SERVER_RECEIPT)),
            Some(server_dst.clone())
        );

        // Client uninstall must leave BoomServer and its uninstaller helper completely intact.
        let un_client = uninstall_client(&client_dst, &setup_exe, false).expect("uninstall client");
        assert!(un_client.removed_files >= 4);
        assert!(!client_dst.exists());
        assert!(srv_uninstaller.join(SETUP_EXE_NAME).is_file());
        assert_eq!(
            fs::read(server_dst.join("state/boom.sqlite3")).unwrap(),
            b"KEEP-ME"
        );

        // Server uninstall with keep_state=true keeps state/, removes binaries and uninstaller helper.
        uninstall_server(&server_dst, &setup_exe, true, false).expect("uninstall keep state");
        assert!(!server_dst.join("BoomServer.exe").exists());
        assert!(!srv_uninstaller.exists());
        assert_eq!(
            fs::read(server_dst.join("state/boom.sqlite3")).unwrap(),
            b"KEEP-ME"
        );

        // Server uninstall with keep_state=false purges remaining files and folder.
        uninstall_server(&server_dst, &setup_exe, false, false).expect("purge server");
        assert!(!server_dst.exists());
    }

    #[test]
    fn uninstall_server_with_external_state_dir_respects_keep_state_and_purge() {
        let tmp = TempDir::new("srv-state-purge");
        let app_dir = tmp.path().join("Programs").join("BoomServer");
        let state_dir = tmp.path().join("BoomServer");
        fs::create_dir_all(app_dir.join("bin")).unwrap();
        fs::write(app_dir.join("BoomServer.exe"), b"MZ-SRV").unwrap();
        fs::write(app_dir.join("bin/kr-service.exe"), b"MZ-SVC").unwrap();
        fs::create_dir_all(&state_dir).unwrap();
        fs::write(state_dir.join("s1-node.key"), b"NODE-KEY").unwrap();
        fs::write(state_dir.join("accounts.sqlite"), b"SQLITE-DATA").unwrap();
        let setup_exe = tmp.path().join("pkg").join(SETUP_EXE_NAME);
        fs::create_dir_all(setup_exe.parent().unwrap()).unwrap();
        fs::write(&setup_exe, b"MZ-SETUP").unwrap();

        let keep_out =
            uninstall_server_with_state_dir(&app_dir, &setup_exe, true, false, Some(&state_dir))
                .expect("uninstall keep external state");
        assert_eq!(keep_out.removed_files, 2);
        assert!(keep_out.kept_state);
        assert!(!app_dir.exists());
        assert_eq!(
            fs::read(state_dir.join("s1-node.key")).unwrap(),
            b"NODE-KEY"
        );
        assert_eq!(
            fs::read(state_dir.join("accounts.sqlite")).unwrap(),
            b"SQLITE-DATA"
        );

        fs::create_dir_all(&app_dir).unwrap();
        fs::write(app_dir.join("BoomServer.exe"), b"MZ-SRV-2").unwrap();
        let purge_out =
            uninstall_server_with_state_dir(&app_dir, &setup_exe, false, false, Some(&state_dir))
                .expect("purge server and external state");
        assert_eq!(purge_out.removed_files, 3);
        assert!(!purge_out.kept_state);
        assert!(!app_dir.exists());
        assert!(!state_dir.exists());
    }

    #[test]
    fn rejects_checksum_tamper_nested_dirs_and_unextracted_zip() {
        let tmp = TempDir::new("tamper");
        let empty = tmp.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(discover_source_root(&empty.join(SETUP_EXE_NAME)).is_none());

        let src = tmp.path().join("pkg");
        write_fixture_payload(&src, true);
        let setup_exe = src.join(SETUP_EXE_NAME);
        fs::write(&setup_exe, b"MZ-SETUP").unwrap();

        let same_plan = InstallPlan {
            source_root: src.clone(),
            self_exe: setup_exe.clone(),
            client_dir: tmp.path().join("same"),
            install_server: true,
            server_dir: tmp.path().join("same/BoomServer"),
            desktop_shortcut: false,
            start_menu_shortcut: false,
            write_os_integration: false,
        };
        assert_eq!(
            install_blocking(&same_plan, |_| {}).unwrap_err(),
            SetupError::SameOrNestedDirs
        );

        // Tamper one byte in CA.exe in payload and expect VerifyFailed.
        fs::write(src.join("LANBoom/data/payload/CA.exe"), b"TAMPERED-FIXTUR").unwrap();
        let bad_plan = InstallPlan {
            source_root: src,
            self_exe: setup_exe,
            client_dir: tmp.path().join("dst-client"),
            install_server: false,
            server_dir: tmp.path().join("dst-server"),
            desktop_shortcut: false,
            start_menu_shortcut: false,
            write_os_integration: false,
        };
        assert!(matches!(
            install_blocking(&bad_plan, |_| {}),
            Err(SetupError::VerifyFailed(_))
        ));
    }
}
