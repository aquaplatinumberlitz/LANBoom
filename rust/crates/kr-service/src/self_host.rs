//! Installation and lifecycle shared by the S1 desktop and headless host.
use crate::{
    accounts::{self, Admin, Store},
    monitoring, platform,
};
use kr_p2p::{
    Invite, SecretKey,
    self_host::{self as p2p, Network, Services},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    fs,
    io::{self, Write},
    net::{Ipv4Addr, SocketAddrV4},
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    process::Command,
    sync::{mpsc, oneshot, watch},
    time::{sleep, timeout},
};
use zeroize::Zeroizing;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub name: String,
    /// Dev/build override only. Without it the bundle's prebuilt `pack-data/`
    /// JSON is used, so end users never choose a game folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<PathBuf>,
}

impl Settings {
    pub fn validate(&self) -> io::Result<()> {
        if !(1..=128).contains(&self.name.len())
            || self.name.chars().any(char::is_control)
            || self.name.trim().is_empty()
        {
            return Err(io::Error::other("invalid server name"));
        }
        if self
            .game
            .as_ref()
            .is_some_and(|game| !game.is_absolute() || !game.is_dir())
        {
            return Err(io::Error::other("invalid game folder override"));
        }
        Ok(())
    }
}

/// Optional dev/build override shared by the desktop and headless host.
pub fn game_from_environment() -> Option<PathBuf> {
    std::env::var_os("BOOM_GAME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Optional `BOOM_UNLOCK_ALL=1` override for `BoomServer` (`S1`).
pub fn unlock_all_from_environment() -> bool {
    std::env::var("BOOM_UNLOCK_ALL").ok().is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// Startup steps, reported separately so a failure names the step that failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    /// Verify the bundle, provision TLS and load the prebuilt game-rule data.
    Package,
    /// Open the account database and the local Host account.
    Accounts,
    /// Start the game service and wait for its health check.
    Service,
    /// Serving; the invite is valid.
    Online,
}

impl Phase {
    /// One-based step number of the preparation steps, if any.
    pub fn step(self) -> Option<u8> {
        match self {
            Self::Package => Some(1),
            Self::Accounts => Some(2),
            Self::Service => Some(3),
            Self::Idle | Self::Online => None,
        }
    }

    pub const STEPS: u8 = 3;

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "stopped",
            Self::Package => "checking the bundle and prebuilt game data",
            Self::Accounts => "preparing the account database",
            Self::Service => "starting the game service",
            Self::Online => "online",
        }
    }
}

/// The pack scope selected by the S1 bundle manifest.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PackScope {
    G1,
    F1,
    F1A,
    F2Optin,
    F3Optin,
    FullGame,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrepareProfile {
    pub pack_scope: PackScope,
    /// Effective runtime setting. The manifest's `friends_unlock_all` is O1 only.
    pub unlock_all: bool,
}

#[derive(Clone, Default)]
pub struct Status {
    pub phase: Phase,
    /// Available after the prepared runtime configuration has been validated.
    pub profile: Option<PrepareProfile>,
    pub ready: bool,
    pub relay_online: bool,
    pub relay_expected: bool,
    pub short_invite: String,
    pub invite: String,
    pub players: u64,
    pub rooms: u64,
    /// Result of the latest manual backup and a counter that changes with it.
    pub backup: Option<Result<PathBuf, String>>,
    pub backups: u64,
}

pub enum Action {
    Stop,
    Rotate,
    /// Snapshot into the private state; optionally copy into a chosen folder.
    Backup(Option<PathBuf>),
}

/// Desktop preferences kept in `settings.json`. Unknown keys are ignored so a
/// newer build can add options without breaking an older one.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Preferences {
    /// `vi`, `en` or `ko`; `None` follows the Windows display language.
    pub language: Option<String>,
    /// Folder that receives a copy of each manual backup.
    pub backup_folder: Option<PathBuf>,
    /// Whether the one-time tray hint was already shown.
    pub tray_hint_shown: bool,
    /// Server-wide Unlock All 100% mode (`--unlock-all` passed to `prepare-s1`).
    #[serde(default)]
    pub unlock_all: bool,
}

pub fn preferences(state: &Path) -> io::Result<Preferences> {
    let path = state.join("settings.json");
    match platform::private_file(&path) {
        Ok(meta) if meta.len() <= 16_384 => Ok(serde_json::from_slice(&fs::read(path)?)?),
        Ok(_) => Err(io::Error::other("settings.json too large")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Preferences::default()),
        Err(error) => Err(error),
    }
}

pub fn save_preferences(state: &Path, preferences: &Preferences) -> io::Result<()> {
    if preferences
        .language
        .as_deref()
        .is_some_and(|language| !["vi", "en", "ko"].contains(&language))
        || preferences
            .backup_folder
            .as_ref()
            .is_some_and(|folder| !folder.is_absolute())
    {
        return Err(io::Error::other("invalid preferences"));
    }
    atomic_private(
        state,
        &state.join("settings.json"),
        &serde_json::to_vec_pretty(preferences)?,
        true,
    )
}

/// JSON response from `kr-package.py prepare-s1`, shared by legacy and full-game bundles.
#[derive(Debug, Deserialize)]
pub struct Prepared {
    pub runtime: PathBuf,
    pub out: PathBuf,
    #[serde(default)]
    pub web_shop_url: Option<String>,
    #[serde(default)]
    pub admin_port: Option<u16>,
}

pub fn state_dir(path: &Path) -> io::Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|p| p == std::path::Component::ParentDir)
    {
        return Err(io::Error::other("state must be an absolute directory"));
    }
    platform::provision_private_dir(path)
}

fn atomic_private(state: &Path, path: &Path, data: &[u8], replace: bool) -> io::Result<()> {
    let temp = state.join(format!(".write-{}-{}", std::process::id(), stamp()?));
    let mut file = platform::private_options()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        if replace {
            // Do not replace a symlink/reparse point or a public file.
            match platform::private_file(path) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            fs::rename(&temp, path)?;
        } else {
            platform::publish_snapshot(&temp, path)?;
        }
        platform::sync_directory(state)
    })();
    if temp.exists() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn stamp() -> io::Result<u128> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos())
}

fn random() -> io::Result<[u8; 32]> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes)
}

fn read_node(path: &Path) -> io::Result<SecretKey> {
    let invalid = || io::Error::other("invalid S1 node key length");
    if platform::private_file(path)?.len() != 32 {
        return Err(invalid());
    }
    let bytes = Zeroizing::new(fs::read(path)?);
    Ok(SecretKey::from_bytes(
        bytes.as_slice().try_into().map_err(|_| invalid())?,
    ))
}

fn node_key(state: &Path) -> io::Result<SecretKey> {
    let path = state.join("s1-node.key");
    match read_node(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let bytes = Zeroizing::new(random()?);
            atomic_private(state, &path, bytes.as_ref(), false)?;
            Ok(SecretKey::from_bytes(&bytes))
        }
        result => result,
    }
}

fn cert(state: &Path) -> io::Result<Vec<u8>> {
    let path = state.join("prelogin_tls-identity").join("certificate.der");
    if !(1..=8192).contains(&fs::metadata(&path)?.len()) {
        return Err(io::Error::other("invalid S1 certificate length"));
    }
    fs::read(path)
}

pub fn invite(state: &Path) -> io::Result<String> {
    platform::private_dir(state)?;
    // Read-only: a command on a state never initialized must not create an identity.
    Ok(Invite::server(
        read_node(&state.join("s1-node.key"))?.public(),
        &cert(state)?,
    )
    .to_string())
}

pub fn short_invite(state: &Path) -> io::Result<String> {
    platform::private_dir(state)?;
    let full = Invite::server(
        read_node(&state.join("s1-node.key"))?.public(),
        &cert(state)?,
    );
    Ok(full
        .server_short()
        .ok_or_else(|| io::Error::other("expected server invite"))?
        .to_string())
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AdminEndpointRecord {
    bind: String,
}

fn is_lower_hex_64(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn generate_hex_token() -> io::Result<Zeroizing<String>> {
    let entropy = Zeroizing::new(random()?);
    let mut token = Zeroizing::new(String::with_capacity(64));
    for byte in entropy.iter() {
        write!(token, "{byte:02x}").expect("writing to a string");
    }
    Ok(token)
}

fn read_admin_token_raw(state: &Path) -> io::Result<Zeroizing<String>> {
    let path = state.join("admin.token");
    let meta = platform::private_file(&path)?;
    if !(64..=66).contains(&meta.len()) {
        return Err(io::Error::other("invalid admin.token length"));
    }
    let bytes = Zeroizing::new(fs::read(&path)?);
    let text = std::str::from_utf8(&bytes).map_err(|_| io::Error::other("invalid admin.token"))?;
    let trimmed = text.trim_end_matches(['\r', '\n']);
    if !is_lower_hex_64(trimmed) {
        return Err(io::Error::other("invalid admin.token format"));
    }
    Ok(Zeroizing::new(trimmed.to_owned()))
}

pub(crate) fn ensure_admin_token_digest(state: &Path) -> io::Result<Zeroizing<[u8; 32]>> {
    platform::private_dir(state)?;
    let path = state.join("admin.token");
    let token = match read_admin_token_raw(state) {
        Ok(token) => token,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let token = generate_hex_token()?;
            atomic_private(state, &path, token.as_bytes(), false)?;
            token
        }
        Err(error) => return Err(error),
    };
    Ok(Zeroizing::new(Sha256::digest(token.as_bytes()).into()))
}

pub(crate) fn rotate_admin_token(state: &Path) -> io::Result<()> {
    platform::private_dir(state)?;
    let token = generate_hex_token()?;
    atomic_private(state, &state.join("admin.token"), token.as_bytes(), true)
}

pub(crate) fn write_admin_endpoint(state: &Path, bind: SocketAddrV4) -> io::Result<()> {
    if *bind.ip() != Ipv4Addr::LOCALHOST || bind.port() == 0 {
        return Err(io::Error::other(
            "admin endpoint must bind 127.0.0.1:<port>",
        ));
    }
    platform::private_dir(state)?;
    let record = AdminEndpointRecord {
        bind: bind.to_string(),
    };
    let bytes = serde_json::to_vec(&record)?;
    atomic_private(state, &state.join("admin-endpoint.json"), &bytes, true)
}

pub(crate) fn remove_admin_endpoint(state: &Path) {
    let _ = fs::remove_file(state.join("admin-endpoint.json"));
}

/// Validate that a browser admin URL strictly targets loopback `/admin#token=<64 lowercase hex>`.
pub fn is_valid_admin_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://127.0.0.1:") else {
        return false;
    };
    let Some((port_str, token)) = rest.split_once("/admin#token=") else {
        return false;
    };
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Ok(port) = port_str.parse::<u16>() else {
        return false;
    };
    port != 0 && port_str == port.to_string() && is_lower_hex_64(token)
}

/// Read the active loopback Web Admin URL with fragment auto-login token from private `$BOOM_STATE`.
pub fn admin_url(state: &Path) -> io::Result<String> {
    platform::private_dir(state)?;
    let endpoint_path = state.join("admin-endpoint.json");
    let meta = platform::private_file(&endpoint_path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            io::Error::new(
                io::ErrorKind::NotFound,
                "admin endpoint is not active (start boom-server first)",
            )
        } else {
            error
        }
    })?;
    if !(1..=1024).contains(&meta.len()) {
        return Err(io::Error::other("invalid admin-endpoint.json size"));
    }
    let record: AdminEndpointRecord = serde_json::from_slice(&fs::read(&endpoint_path)?)
        .map_err(|_| io::Error::other("invalid admin-endpoint.json"))?;
    let addr: SocketAddrV4 = record
        .bind
        .parse()
        .map_err(|_| io::Error::other("invalid admin-endpoint bind address"))?;
    if *addr.ip() != Ipv4Addr::LOCALHOST || addr.port() == 0 || record.bind != addr.to_string() {
        return Err(io::Error::other(
            "admin endpoint must be bound to 127.0.0.1:<1..=65535>",
        ));
    }
    let token = read_admin_token_raw(state)?;
    let url = format!("http://127.0.0.1:{}/admin#token={}", addr.port(), *token);
    if !is_valid_admin_url(&url) {
        return Err(io::Error::other("invalid admin URL"));
    }
    Ok(url)
}

pub fn settings(state: &Path) -> io::Result<Option<Settings>> {
    let path = state.join("self-host.json");
    match platform::private_file(&path) {
        Ok(meta) if meta.len() <= 16_384 => Ok(Some(serde_json::from_slice(&fs::read(path)?)?)),
        Ok(_) => Err(io::Error::other("settings too large")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn save_settings(state: &Path, settings: &Settings) -> io::Result<()> {
    settings.validate()?;
    atomic_private(
        state,
        &state.join("self-host.json"),
        &serde_json::to_vec(settings)?,
        true,
    )
}

fn first_account(state: &Path) -> io::Result<()> {
    let db = state.join("accounts.sqlite");
    let _instance = crate::operations::lock_database(&db)?;
    let mut store = if db.exists() {
        Store::open_existing(&db)
    } else {
        Store::open(&db)
    }
    .map_err(io::Error::other)?;
    const LOGIN: &str = "HostAdmin";
    match store.lookup(LOGIN) {
        Ok(_) => return Ok(()),
        Err(accounts::Error::InvalidCredentials) => {}
        Err(error) => return Err(io::Error::other(error)),
    }
    let path = state.join("host-account.json");
    let password = match platform::private_file(&path) {
        Ok(meta) if meta.len() <= 1024 => {
            let data = Zeroizing::new(fs::read(path)?);
            let value = serde_json::from_slice::<HostAccount>(&data)?;
            if value.login != LOGIN || value.password.len() != 64 {
                return Err(io::Error::other("invalid local host account record"));
            }
            value.password
        }
        Ok(_) => return Err(io::Error::other("invalid local host account record")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let entropy = Zeroizing::new(random()?);
            let mut password = Zeroizing::new(String::with_capacity(64));
            for byte in entropy.iter() {
                write!(password, "{byte:02x}").expect("writing to a string");
            }
            let record = serde_json::to_vec_pretty(&HostAccount {
                login: LOGIN.into(),
                password,
            })?;
            let record = Zeroizing::new(record);
            atomic_private(state, &path, &record, false)?;
            serde_json::from_slice::<HostAccount>(&record)?.password
        }
        Err(error) => return Err(error),
    };
    let admin = Admin {
        actor: "boom-server",
        reason: "Provision initial local host account",
    };
    store
        .create_account(&admin, LOGIN, LOGIN, password.as_bytes(), None)
        .map_err(io::Error::other)?;
    Ok(())
}

#[derive(Deserialize, Serialize)]
struct HostAccount {
    login: String,
    password: Zeroizing<String>,
}

fn pack_scope(root: &Path, expected: &str) -> io::Result<PackScope> {
    #[derive(Deserialize)]
    struct ManifestScope {
        pack_scope: PackScope,
    }
    let manifest = fs::read(root.join("manifest.json"))?;
    if crate::sha256_hex(&manifest) != expected {
        return Err(io::Error::other("S1 manifest hash mismatch"));
    }
    Ok(serde_json::from_slice::<ManifestScope>(&manifest)?.pack_scope)
}

async fn prepare(
    root: &Path,
    state: &Path,
    game: Option<&Path>,
    unlock_all: bool,
) -> io::Result<(PackScope, Prepared)> {
    #[cfg(windows)]
    let python = root.join("python").join("python.exe");
    #[cfg(not(windows))]
    let python = PathBuf::from("python3");
    let expected = fs::read_to_string(root.join("manifest.sha256"))?;
    let mut command = Command::new(python);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
        .current_dir(root)
        .arg(root.join("kr-package.py"))
        .arg("prepare-s1")
        .args(["--manifest-sha256", expected.trim()])
        .arg("--state")
        .arg(state);
    if let Ok(language) = std::env::var("BOOM_SHOP_LANG") {
        if !matches!(language.as_str(), "vi" | "en" | "ko") {
            return Err(io::Error::other("invalid BOOM_SHOP_LANG"));
        }
        command.arg("--shop-lang").arg(language);
    }
    if unlock_all {
        command.arg("--unlock-all");
    }
    // The bundle's prebuilt JSON is the default; a game folder only re-exports.
    if let Some(game) = game {
        command.arg("--game-dir").arg(game);
    }
    let output = command.stdin(Stdio::null()).output().await?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    // Python verifies the bundle and chooses the exporter from its manifest.
    // Its stdout does not repeat the pack scope or the runtime unlock flag.
    Ok((
        pack_scope(root, expected.trim())?,
        serde_json::from_slice(&output.stdout)?,
    ))
}

pub async fn backup(state: &Path) -> io::Result<PathBuf> {
    let parent = state.join("manual-backups");
    platform::provision_private_dir(&parent)?;
    let path = parent.join(format!("accounts-{}.sqlite", stamp()?));
    let database = state.join("accounts.sqlite");
    let output = path.clone();
    tokio::task::spawn_blocking(move || crate::accounts::snapshot(&database, &output))
        .await
        .map_err(io::Error::other)?
        .map_err(io::Error::other)?;
    Ok(path)
}

/// Manual backup; a chosen folder receives a copy of the verified snapshot.
pub async fn backup_to(state: &Path, folder: Option<PathBuf>) -> io::Result<PathBuf> {
    let snapshot = backup(state).await?;
    let Some(folder) = folder else {
        return Ok(snapshot);
    };
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(io::Error::other(format!(
            "backup folder is not available: {}",
            folder.display()
        )));
    }
    let name = snapshot
        .file_name()
        .ok_or_else(|| io::Error::other("backup name"))?;
    let destination = folder.join(name);
    tokio::task::spawn_blocking(move || {
        let mut source = fs::File::open(&snapshot)?;
        // The copy still holds password hashes: owner-only, never overwrite.
        let mut target = platform::private_options()
            .write(true)
            .create_new(true)
            .open(&destination)?;
        io::copy(&mut source, &mut target)?;
        target.sync_all()?;
        Ok(destination)
    })
    .await
    .map_err(io::Error::other)?
}

fn step<T>(phase: Phase, result: io::Result<T>) -> io::Result<T> {
    result.map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "step {}/{} ({}): {error}",
                phase.step().unwrap_or(0),
                Phase::STEPS,
                phase.label()
            ),
        )
    })
}

pub async fn listen(
    root: PathBuf,
    state: PathBuf,
    settings: Settings,
    bind: SocketAddrV4,
    network: Network,
    actions: mpsc::Receiver<Action>,
    status: watch::Sender<Status>,
) -> io::Result<()> {
    state_dir(&state)?;
    settings.validate()?;
    let _lock = platform::lock_private_file(&state.join("service.lock"))?;
    status.send_modify(|s| s.phase = Phase::Package);
    let unlock_all =
        preferences(&state).map(|p| p.unlock_all).unwrap_or(false) || unlock_all_from_environment();
    let (mut pack_scope, mut prep) = step(
        Phase::Package,
        prepare(&root, &state, settings.game.as_deref(), unlock_all).await,
    )?;
    let mut key = node_key(&state)?;
    let certificate = step(Phase::Package, cert(&state))?;
    status.send_modify(|s| s.phase = Phase::Accounts);
    let state_for_account = state.clone();
    step(
        Phase::Accounts,
        tokio::task::spawn_blocking(move || first_account(&state_for_account))
            .await
            .map_err(io::Error::other)
            .and_then(|result| result),
    )?;
    // Existing fixture paths in the manifest are rooted at the bundle.
    std::env::set_current_dir(&root)?;
    let mut host = Host {
        state,
        settings,
        bind,
        network,
        actions,
        status,
    };
    while host
        .serve_instance(pack_scope, prep, key, &certificate)
        .await?
    {
        // Reboot the inner transports too. Dropping the outer UDP bridge
        // cannot deliver the inner QUIC CLOSE, and can otherwise leave an
        // active account owner until its timeout.
        let bytes = Zeroizing::new(random()?);
        atomic_private(
            &host.state,
            &host.state.join("s1-node.key"),
            bytes.as_ref(),
            true,
        )?;
        rotate_admin_token(&host.state)?;
        key = SecretKey::from_bytes(&bytes);
        host.status.send_modify(|s| s.phase = Phase::Package);
        let next_unlock_all = preferences(&host.state)
            .map(|p| p.unlock_all)
            .unwrap_or(false)
            || unlock_all_from_environment();
        (pack_scope, prep) = step(
            Phase::Package,
            prepare(
                &root,
                &host.state,
                host.settings.game.as_deref(),
                next_unlock_all,
            )
            .await,
        )?;
    }
    Ok(())
}

struct Host {
    state: PathBuf,
    settings: Settings,
    bind: SocketAddrV4,
    network: Network,
    actions: mpsc::Receiver<Action>,
    status: watch::Sender<Status>,
}

impl Host {
    async fn serve_instance(
        &mut self,
        pack_scope: PackScope,
        prep: Prepared,
        key: SecretKey,
        certificate: &[u8],
    ) -> io::Result<bool> {
        let profile = step(Phase::Package, crate::load_config(&prep.runtime))?;
        let admission = profile
            .config
            .diagnostic_two_lobby
            .as_ref()
            .and_then(|c| c.account_admission.as_ref())
            .ok_or_else(|| io::Error::other("S1 needs managed accounts"))?;
        let prepared_profile = PrepareProfile {
            pack_scope,
            unlock_all: admission.unlock_all_catalog,
        };
        let services = Services {
            prelogin: admission
                .prelogin_tls
                .as_ref()
                .ok_or_else(|| io::Error::other("S1 needs prelogin TLS"))?
                .bind,
            relay: profile
                .config
                .authenticated_relay
                .as_ref()
                .ok_or_else(|| io::Error::other("S1 needs authenticated relay"))?
                .bind,
            launcher: admission.public_launcher.as_ref().map(|c| c.bind),
            name: self.settings.name.clone(),
            certificate: certificate.to_vec(),
        };
        self.status.send_modify(|s| {
            s.phase = Phase::Service;
            s.profile = Some(prepared_profile);
        });
        let endpoint = self.network.endpoint(self.bind, Some(key)).await?;
        let (stop, stopped) = oneshot::channel();
        let out = prep.out;
        let mut service = std::pin::pin!(crate::serve_self_host(profile, &out, async {
            let _ = stopped.await;
            Ok(())
        }));
        let wait_ready = async {
            loop {
                if monitoring::check(&out).is_ok() {
                    return Ok::<_, io::Error>(());
                }
                sleep(Duration::from_millis(150)).await;
            }
        };
        tokio::select! {
            result = &mut service => return result.map(|()| false),
            result = timeout(Duration::from_secs(20), wait_ready) => {
                if let Err(error) = result {
                    let _ = stop.send(());
                    service.await?;
                    return step(Phase::Service, Err(error.into()));
                }
            }
        }
        let relay_expected = !matches!(self.network, Network::Local);
        let full_invite = Invite::server(endpoint.id(), certificate);
        let short_invite_str = full_invite
            .server_short()
            .map(|sv| sv.to_string())
            .unwrap_or_else(|| full_invite.to_string());
        let quic_port = endpoint
            .bound_sockets()
            .into_iter()
            .find(|addr| addr.is_ipv4())
            .map(|addr| addr.port())
            .unwrap_or(self.bind.port());
        let _mdns = if let Invite::Server { node, tls_sha256 } = &full_invite {
            kr_p2p::room::Discovery::new()
                .and_then(|d| {
                    d.advertise_server(*node, tls_sha256, quic_port)?;
                    Ok(d)
                })
                .ok()
        } else {
            None
        };
        let directory_task = matches!(self.network, Network::Public).then(|| {
            let relays = kr_p2p::directory::DEFAULT_RELAYS
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
            let inv = full_invite.clone();
            let ep = endpoint.clone();
            tokio::spawn(async move {
                let _ =
                    kr_p2p::directory::publish_server_with_endpoint(inv, Some(ep), relays).await;
            })
        });
        let mut backups = tokio::task::JoinSet::new();
        let mut timer = tokio::time::interval(Duration::from_secs(2));
        self.status.send_replace(Status {
            phase: Phase::Online,
            profile: Some(prepared_profile),
            short_invite: short_invite_str,
            invite: full_invite.to_string(),
            ready: true,
            relay_expected,
            relay_online: p2p::relay_connected(&endpoint),
            ..Status::default()
        });
        let result = {
            let server = p2p::serve(&endpoint, services);
            tokio::pin!(server);
            loop {
                tokio::select! {
                    ret = &mut server => break ret.map(|()| false),
                    ret = &mut service => return ret.map(|()| false),
                    _ = timer.tick() => {
                        let relay_online = relay_expected && p2p::relay_connected(&endpoint);
                        self.status.send_modify(|s| {
                            s.relay_online = relay_online;
                            if let Ok(health) = monitoring::check(&out) {
                                s.ready = true;
                                s.players = health["lobby"]["online_players"].as_u64().unwrap_or(0);
                                s.rooms = health["lobby"]["room_count"].as_u64().unwrap_or(0);
                            } else {
                                s.ready = false;
                            }
                        });
                    }
                    action = self.actions.recv() => match action {
                        Some(Action::Rotate) => break Ok(true),
                        Some(Action::Backup(folder)) if backups.is_empty() => {
                            let state = self.state.clone();
                            backups.spawn(async move { backup_to(&state, folder).await });
                        }
                        Some(Action::Backup(_)) => {}
                        Some(Action::Stop) | None => break Ok(false),
                    },
                    Some(result) = backups.join_next(), if !backups.is_empty() => {
                        self.status.send_modify(|s| {
                            s.backups += 1;
                            s.backup = Some(match result {
                                Ok(Ok(path)) => Ok(path),
                                Ok(Err(error)) => Err(error.to_string()),
                                Err(error) => Err(error.to_string()),
                            });
                        });
                    }
                }
            }
        };
        if let Some(task) = directory_task {
            task.abort();
        }
        self.status.send_replace(Status::default());
        let _ = stop.send(());
        let (stopped, ()) = tokio::join!(service, endpoint.close());
        while backups.join_next().await.is_some() {}
        stopped?;
        result
    }
}

pub async fn command_line_stop(actions: mpsc::Sender<Action>) -> io::Result<()> {
    let mut signals = platform::Shutdown::new()?;
    signals.recv().await?;
    actions.send(Action::Stop).await.map_err(io::Error::other)
}

pub fn network_from_environment() -> io::Result<Network> {
    if std::env::var_os("BOOM_OFFLINE").is_some_and(|value| value == "1") {
        Ok(Network::Local)
    } else if let Some(url) = std::env::var_os("BOOM_RELAY_URL") {
        let relay = url
            .to_str()
            .ok_or_else(|| io::Error::other("invalid relay URL"))?
            .parse()
            .map_err(io::Error::other)?;
        let quic_port = std::env::var("BOOM_RELAY_QUIC_PORT")
            .ok()
            .map_or(Ok(7842), |value| value.parse().map_err(io::Error::other))?;
        let ca_der = std::env::var_os("BOOM_RELAY_CA").map_or_else(
            || Ok(Vec::new()),
            |path| {
                if fs::metadata(&path)?.len() > 16384 {
                    return Err(io::Error::other("private relay CA exceeds size limit"));
                }
                fs::read(path)
            },
        )?;
        Ok(Network::Private {
            relay,
            quic_port,
            ca_der,
        })
    } else {
        Ok(Network::Public)
    }
}

pub fn bind_from_environment() -> io::Result<SocketAddrV4> {
    std::env::var("BOOM_BIND")
        .unwrap_or_else(|_| "0.0.0.0:41600".into())
        .parse()
        .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new(case: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "kr-self-host-{case}-{}-{}",
                std::process::id(),
                stamp().unwrap()
            ));
            state_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn settings_default_to_prebuilt_data_and_keep_old_game_override() {
        let state = Temp::new("settings");
        let prebuilt = Settings {
            name: "Boom Club".into(),
            game: None,
        };
        prebuilt.validate().unwrap();
        save_settings(&state.0, &prebuilt).unwrap();
        let saved = fs::read_to_string(state.0.join("self-host.json")).unwrap();
        assert!(!saved.contains("game"), "{saved}");
        assert!(settings(&state.0).unwrap().unwrap().game.is_none());
        // Files written by earlier builds still name a game folder.
        let old = serde_json::json!({"name": "Old", "game": state.0});
        let old: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(old.game.as_deref(), Some(state.0.as_path()));
        old.validate().unwrap();
        let missing = Settings {
            game: Some(state.0.join("missing")),
            ..prebuilt.clone()
        };
        assert!(missing.validate().is_err());
        let relative = Settings {
            game: Some("game".into()),
            ..prebuilt
        };
        assert!(relative.validate().is_err());
        for name in ["", "  ", "a\nb"] {
            let invalid = Settings {
                name: name.into(),
                game: None,
            };
            assert!(invalid.validate().is_err(), "{name:?}");
        }
    }

    #[test]
    fn pack_scope_comes_from_the_pinned_manifest_and_accepts_legacy_bundles() {
        let root = Temp::new("manifest");
        for (scope, expected) in [
            ("g1", PackScope::G1),
            ("f1", PackScope::F1),
            ("f1-a", PackScope::F1A),
            ("f2-optin", PackScope::F2Optin),
            ("f3-optin", PackScope::F3Optin),
            ("full-game", PackScope::FullGame),
        ] {
            let json = serde_json::json!({"pack_scope": scope, "friends_unlock_all": true});
            let bytes = serde_json::to_vec(&json).unwrap();
            fs::write(root.0.join("manifest.json"), &bytes).unwrap();
            assert_eq!(
                pack_scope(&root.0, &crate::sha256_hex(&bytes)).unwrap(),
                expected
            );
        }
        assert!(pack_scope(&root.0, "wrong pin").is_err());
    }

    #[test]
    fn preferences_persist_in_settings_json_and_reject_unknown_languages() {
        let state = Temp::new("preferences");
        assert_eq!(preferences(&state.0).unwrap(), Preferences::default());
        let chosen = Preferences {
            language: Some("vi".into()),
            backup_folder: Some(state.0.clone()),
            tray_hint_shown: true,
            unlock_all: true,
        };
        save_preferences(&state.0, &chosen).unwrap();
        assert_eq!(preferences(&state.0).unwrap(), chosen);
        fs::write(
            state.0.join("settings.json"),
            br#"{"language":"ko","future_option":1}"#,
        )
        .unwrap();
        assert_eq!(
            preferences(&state.0).unwrap().language.as_deref(),
            Some("ko")
        );
        let invalid = Preferences {
            language: Some("fr".into()),
            ..Preferences::default()
        };
        assert!(save_preferences(&state.0, &invalid).is_err());
        let relative = Preferences {
            backup_folder: Some("backups".into()),
            ..Preferences::default()
        };
        assert!(save_preferences(&state.0, &relative).is_err());
    }

    #[test]
    fn startup_steps_are_numbered_and_named_in_errors() {
        assert_eq!(
            [Phase::Package, Phase::Accounts, Phase::Service].map(Phase::step),
            [Some(1), Some(2), Some(3)]
        );
        assert_eq!(Phase::Online.step(), None);
        let error = step::<()>(Phase::Accounts, Err(io::Error::other("locked"))).unwrap_err();
        assert_eq!(
            error.to_string(),
            "step 2/3 (preparing the account database): locked"
        );
    }

    #[tokio::test]
    async fn backup_copies_a_verified_snapshot_into_the_chosen_folder() {
        let state = Temp::new("backup");
        drop(Store::open(&state.0.join("accounts.sqlite")).unwrap());
        let folder = Temp::new("backup-copy");
        let copy = backup_to(&state.0, Some(folder.0.clone())).await.unwrap();
        assert_eq!(copy.parent(), Some(folder.0.as_path()));
        let name = copy.file_name().unwrap();
        let private = state.0.join("manual-backups").join(name);
        assert_eq!(fs::read(&copy).unwrap(), fs::read(&private).unwrap());
        crate::accounts::verify_snapshot(&private).unwrap();
        platform::private_file(&copy).unwrap();
        let missing = backup_to(&state.0, Some(folder.0.join("missing"))).await;
        assert!(missing.is_err());
    }

    #[tokio::test]
    async fn self_host_leaves_kr_ports_free_for_same_pc_companion() {
        let companion_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let occupied_port = companion_listener.local_addr().unwrap().port();
        let pin = crate::FixturePin {
            path: PathBuf::new(),
            bytes: 0,
            sha256: "0".repeat(64),
        };
        let make_validated = || crate::Validated {
            config: crate::Config {
                udp_relay: None,
                authenticated_relay: None,
                schema: "kr-rust-diagnostic-v1".into(),
                diagnostic_login_error_only: true,
                bind: std::net::Ipv4Addr::LOCALHOST,
                allowed_peers: vec![std::net::Ipv4Addr::LOCALHOST],
                network_scope: crate::network::NetworkScope::default(),
                ports: vec![occupied_port],
                max_connections: 4,
                idle_timeout_seconds: 5,
                write_timeout_ms: 1000,
                bootstrap: pin.clone(),
                login_error: pin.clone(),
                wcp_second: pin.clone(),
                diagnostic_local_lobby: None,
                bot_mode: Default::default(),
                initial_bots: 0,
                bot_difficulty: Default::default(),
                diagnostic_two_lobby: None,
            },
            bootstrap: vec![0; 15],
            error_header: [0; kr_wire::HEADER_LEN],
            wcp_second: vec![0; 16],
            lobby: None,
            bound: None,
            accounts: None,
        };
        let dir = Temp::new("same-pc-ports");
        let raw_err =
            crate::serve_until(make_validated(), &dir.0.join("raw"), std::future::pending())
                .await
                .unwrap_err();
        assert_eq!(raw_err.kind(), io::ErrorKind::AddrInUse);

        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        let out_self = dir.0.join("self-host");
        let mut running =
            std::pin::pin!(crate::serve_self_host(make_validated(), &out_self, async {
                let _ = stop_rx.await;
                Ok(())
            }));
        let wait_ready = async {
            loop {
                if let Ok(text) =
                    tokio::fs::read_to_string(out_self.join("service-state.json")).await
                    && text.contains("\"ready\":true")
                {
                    return;
                }
                sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::select! {
            res = &mut running => panic!("self_host exited early: {res:?}"),
            res = timeout(Duration::from_secs(5), wait_ready) => res.unwrap(),
        }
        let _ = stop_tx.send(());
        running.await.unwrap();
        drop(companion_listener);
    }

    #[test]
    fn admin_url_validates_private_state_loopback_bind_and_rotation() {
        let state = Temp::new("admin-url");
        // Offline before endpoint file exists.
        assert!(admin_url(&state.0).is_err());

        let digest1 = ensure_admin_token_digest(&state.0).unwrap();
        let digest1_again = ensure_admin_token_digest(&state.0).unwrap();
        assert_eq!(*digest1, *digest1_again);

        write_admin_endpoint(&state.0, "127.0.0.1:18494".parse().unwrap()).unwrap();
        let url1 = admin_url(&state.0).unwrap();
        assert!(is_valid_admin_url(&url1));
        assert!(url1.starts_with("http://127.0.0.1:18494/admin#token="));

        // Non-loopback or query-token URLs must never validate.
        let tok = url1.split_once("#token=").unwrap().1;
        assert!(!is_valid_admin_url(&format!(
            "http://0.0.0.0:18494/admin#token={tok}"
        )));
        assert!(!is_valid_admin_url(&format!(
            "http://127.0.0.1:0/admin#token={tok}"
        )));
        assert!(!is_valid_admin_url(&format!(
            "http://127.0.0.1:18494/admin?token={tok}"
        )));
        assert!(write_admin_endpoint(&state.0, "127.0.0.2:18494".parse().unwrap()).is_err());

        // Rotation replaces admin.token and changes its digest.
        rotate_admin_token(&state.0).unwrap();
        let digest2 = ensure_admin_token_digest(&state.0).unwrap();
        assert_ne!(*digest1, *digest2);
        let url2 = admin_url(&state.0).unwrap();
        assert_ne!(url1, url2);
        assert!(is_valid_admin_url(&url2));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let token_path = state.0.join("admin.token");
            fs::set_permissions(&token_path, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(admin_url(&state.0).is_err());
            fs::set_permissions(&token_path, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(admin_url(&state.0).is_ok());
        }

        remove_admin_endpoint(&state.0);
        assert!(admin_url(&state.0).is_err());
    }
}
