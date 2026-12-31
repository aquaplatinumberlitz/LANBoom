//! Own the game and its loopback TLS companion for one launcher session.
use crate::Language;
use crate::diag::PRELOGIN_SLOTS;
use kr_tunnel::prelogin::{ACCOUNT_SESSION_ENDED_EXIT, heartbeat, trace::LOG_NAME};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    net::SocketAddrV4,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum DisplayMode {
    #[default]
    Auto,
    Scale1x,
    Scale1_5x,
    Scale2x,
    Borderless,
}

impl DisplayMode {
    pub(crate) const ALL: [Self; 5] = [
        Self::Auto,
        Self::Scale1x,
        Self::Scale1_5x,
        Self::Scale2x,
        Self::Borderless,
    ];

    pub(crate) fn env_value(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Scale1x => "800x600",
            Self::Scale1_5x => "1200x900",
            Self::Scale2x => "1600x1200",
            Self::Borderless => "borderless",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LaunchOptions {
    pub display_compat: bool,
    pub ime_guard: bool,
    pub display_mode: DisplayMode,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            display_compat: true,
            ime_guard: true,
            display_mode: DisplayMode::Auto,
        }
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    pub server: Option<SocketAddrV4>,
    pub certificate: Option<PathBuf>,
    #[serde(default)]
    pub server_name: Option<String>,
    #[serde(default)]
    pub release_url: Option<String>,
    #[serde(default)]
    pub web_shop_url: Option<String>,
    prelogin_server: Option<SocketAddrV4>,
    prelogin_certificate: Option<PathBuf>,
    // A runtime-only port, owned by the selected S1 bridge.
    #[serde(skip)]
    prelogin_relay: Option<SocketAddrV4>,
    companion: PathBuf,
    pub ports: Vec<u16>,
    pub bundle: PathBuf,
    pub manifest_sha256: String,
    // The offline package preflight validates these pins. The launcher uses
    // the pinned player manifest separately to verify the game installation.
    #[serde(default, rename = "file_hashes")]
    _file_hashes: Option<serde::de::IgnoredAny>,
    pub installation: PathBuf,
    pub state: PathBuf,
    #[serde(default)]
    pub wine: Option<PathBuf>,
    #[serde(skip)]
    launch_options: LaunchOptions,
    #[serde(default)]
    pub udp_backend: kr_tunnel::UdpBackend,
    pub friends: Option<crate::friends::Config>,
    #[serde(default)]
    pub friends_directory: Vec<String>,
}
impl Config {
    pub fn with_launch_options(mut self, options: LaunchOptions) -> Self {
        self.launch_options = options;
        self
    }

    pub fn package_prefix(&self) -> Option<&str> {
        self.manifest_sha256
            .get(..8)
            .filter(|prefix| prefix.bytes().all(|b| b.is_ascii_hexdigit()))
    }

    #[cfg(windows)]
    pub fn companion(&self) -> &Path {
        &self.companion
    }

    pub fn route(&self) -> Option<crate::servers::Route> {
        Some(crate::servers::Route {
            account: self.server?,
            account_cert: self.certificate.clone()?,
            game: self.prelogin_server?,
            game_cert: self.prelogin_certificate.clone()?,
            relay: self.prelogin_relay,
        })
    }

    pub fn with_route(mut self, route: &crate::servers::Route) -> Self {
        self.server = Some(route.account);
        self.certificate = Some(route.account_cert.clone());
        self.prelogin_server = Some(route.game);
        self.prelogin_certificate = Some(route.game_cert.clone());
        self.prelogin_relay = route.relay;
        self
    }

    pub fn release_url(&self) -> Option<&str> {
        self.release_url
            .as_deref()
            .and_then(crate::desktop::drive_url)
    }

    pub fn web_shop_url(&self) -> Option<&str> {
        let raw = self.web_shop_url.as_deref()?;
        if raw.trim() != raw || raw.len() > 64 || raw.bytes().any(|b| b.is_ascii_control()) {
            return None;
        }
        let rest = raw.strip_prefix("http://")?;
        if rest.contains(['@', '?', '#']) {
            return None;
        }
        let authority = match rest.split_once('/') {
            Some((auth, "")) => auth,
            Some(_) => return None,
            None => rest,
        };
        let addr: SocketAddrV4 = authority.parse().ok()?;
        (!addr.ip().is_unspecified()
            && !addr.ip().is_multicast()
            && !addr.ip().is_broadcast()
            && addr.port() != 0)
            .then_some(raw)
    }

    #[cfg(test)]
    pub(crate) fn test_tls_config(
        server: Option<SocketAddrV4>,
        certificate: Option<PathBuf>,
    ) -> Self {
        Self {
            server,
            certificate,
            server_name: None,
            release_url: None,
            web_shop_url: None,
            prelogin_server: None,
            prelogin_certificate: None,
            prelogin_relay: None,
            companion: PathBuf::new(),
            ports: vec![3808],
            bundle: PathBuf::new(),
            manifest_sha256: "0".repeat(64),
            _file_hashes: None,
            installation: PathBuf::new(),
            state: PathBuf::new(),
            wine: None,
            launch_options: LaunchOptions::default(),
            udp_backend: kr_tunnel::UdpBackend::default(),
            friends: None,
            friends_directory: Vec::new(),
        }
    }

    pub fn load() -> io::Result<Self> {
        let path = if let Some(path) = std::env::args_os().nth(1) {
            PathBuf::from(path)
        } else {
            let beside = std::env::current_exe()?.with_file_name("launcher.json");
            let data = beside.with_file_name("data").join("launcher.json");
            if data.is_file() { data } else { beside }
        };
        let path = path.canonicalize()?;
        let root = path
            .parent()
            .ok_or_else(|| io::Error::other("launcher config root"))?;
        let mut cfg: Self = serde_json::from_slice(&fs::read(&path)?).map_err(io::Error::other)?;
        for path in [
            &mut cfg.companion,
            &mut cfg.bundle,
            &mut cfg.installation,
            &mut cfg.state,
        ] {
            if !path.is_absolute() {
                *path = root.join(&*path);
            }
        }
        if let Some(wine) = &mut cfg.wine {
            if !wine.is_absolute() {
                *wine = root.join(&*wine);
            }
            *wine = wine.canonicalize()?;
        }
        for path in [&mut cfg.companion, &mut cfg.bundle] {
            *path = path.canonicalize()?;
        }
        for path in [&mut cfg.certificate, &mut cfg.prelogin_certificate]
            .into_iter()
            .flatten()
        {
            if !path.is_absolute() {
                *path = root.join(&*path);
            }
            *path = path.canonicalize()?;
        }
        let configured = [
            cfg.server.is_some(),
            cfg.prelogin_server.is_some(),
            cfg.certificate.is_some(),
            cfg.prelogin_certificate.is_some(),
        ];
        if configured.iter().any(|&present| present) && !configured.iter().all(|&present| present) {
            return Err(io::Error::other("incomplete online server route"));
        }
        if let Some(friends) = &mut cfg.friends {
            friends.resolve(root)?;
        }
        for address in [cfg.server, cfg.prelogin_server].into_iter().flatten() {
            if address.port() == 0
                || address.ip().is_unspecified()
                || address.ip().is_multicast()
                || address.ip().is_broadcast()
            {
                return Err(io::Error::other("launcher endpoint bounds"));
            }
        }
        if !(1..=32).contains(&cfg.ports.len()) || cfg.ports.contains(&0) {
            return Err(io::Error::other("launcher local port bounds"));
        }
        fs::create_dir_all(&cfg.state)?;
        cfg.state = cfg.state.canonicalize()?;
        let parent = cfg
            .installation
            .parent()
            .ok_or_else(|| io::Error::other("installation parent"))?
            .canonicalize()?;
        cfg.installation = parent.join(
            cfg.installation
                .file_name()
                .ok_or_else(|| io::Error::other("installation name"))?,
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&cfg.state, fs::Permissions::from_mode(0o700))?;
        }
        Ok(cfg)
    }
}

#[derive(Clone)]
pub(crate) struct Session(pub Arc<Mutex<OwnedSession>>);
pub(crate) struct OwnedSession {
    _installation_lock: fs::File,
    companion: Child,
    game: Option<Child>,
    wine_runtime: Option<(PathBuf, PathBuf)>,
    #[cfg(windows)]
    job: Option<crate::windows_game::JobObject>,
    #[cfg(windows)]
    ime_guard: Option<crate::windows_game::ImeGuard>,
    run: PathBuf,
    state: PathBuf,
    started_at: SystemTime,
    stopping: bool,
    exit: Option<(&'static str, Option<i32>)>,
    heartbeat_stop: Option<std::sync::mpsc::Sender<()>>,
    heartbeat_thread: Option<thread::JoinHandle<()>>,
    stderr_thread: Option<thread::JoinHandle<()>>,
    game_ended_at: Option<Instant>,
    companion_ended_at: Option<Instant>,
}

#[derive(PartialEq, Eq)]
pub(crate) enum End {
    Stopped,
    Failed,
    SessionEnded,
    RoomClosed,
}
impl OwnedSession {
    pub fn request_stop(&mut self) {
        self.stopping = true;
        #[cfg(windows)]
        drop(self.ime_guard.take());
        if let Some(game) = self.game.as_mut() {
            let _ = game.kill();
        }
        let _ = fs::write(self.run.join("cancel"), []);
    }
    pub fn poll(&mut self) -> Option<End> {
        // Heartbeat is driven continuously by the dedicated background OS thread
        // spawned in `start_inner()`, so hidden-in-tray UI stalls never expire it.
        let game = self.game.as_mut()?.try_wait();
        let companion = self.companion.try_wait();
        if matches!(&companion, Ok(Some(status)) if status.code() == Some(ACCOUNT_SESSION_ENDED_EXIT))
        {
            self.exit = Some(("companion", Some(ACCOUNT_SESSION_ENDED_EXIT)));
            return Some(if self.stopping {
                End::Stopped
            } else {
                End::SessionEnded
            });
        }
        if !self.stopping
            && matches!(&companion, Ok(Some(status)) if status.code() == Some(kr_tunnel::prelogin::friends::ROOM_CLOSED_EXIT))
        {
            return Some(End::RoomClosed);
        }
        match game {
            Ok(Some(status)) => {
                // A native EOF can end the game before the companion exits.
                if !self.stopping
                    && matches!(companion, Ok(None))
                    && self
                        .game_ended_at
                        .get_or_insert_with(Instant::now)
                        .elapsed()
                        < Duration::from_secs(1)
                {
                    return None;
                }
                self.exit = Some(("game", status.code()));
                Some(if status.success() || self.stopping {
                    End::Stopped
                } else {
                    End::Failed
                })
            }
            Err(_) => {
                self.exit = Some(("game_wait", None));
                Some(End::Failed)
            }
            Ok(None) => {
                // On lobby exit the client closes its socket before exiting.
                // The companion can therefore finish a few UI ticks earlier.
                // Keep polling without blocking the UI; only a successful game
                // exit can turn this race into a normal stop.
                if !self.stopping
                    && matches!(&companion, Ok(Some(status)) if status.code() == Some(1))
                    && self
                        .companion_ended_at
                        .get_or_insert_with(Instant::now)
                        .elapsed()
                        < Duration::from_secs(2)
                {
                    return None;
                }
                self.exit = match companion {
                    Ok(None) => return None,
                    Ok(Some(status)) => Some(("companion", status.code())),
                    Err(_) => Some(("companion_wait", None)),
                };
                Some(if self.stopping {
                    End::Stopped
                } else {
                    End::Failed
                })
            }
        }
    }
}
impl Drop for OwnedSession {
    fn drop(&mut self) {
        let was_stopping = self.stopping;
        self.request_stop();
        drop(self.heartbeat_stop.take());
        if let Some(handle) = self.heartbeat_thread.take() {
            let _ = handle.join();
        }
        if let Some(game) = self.game.as_mut()
            && let Ok(status) = game.wait()
            && self.exit.is_none()
        {
            self.exit = Some(("game_drop", status.code()));
        }
        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }
        if let Some((wine, prefix)) = self.wine_runtime.take() {
            stop_wine(&wine, &prefix);
        }
        if !wait_for_exit(&mut self.companion, Duration::from_secs(3)) {
            let _ = self.companion.kill();
            let _ = self.companion.wait();
        }
        #[cfg(windows)]
        drop(self.job.take());
        let (first, exit_code) = self.exit.unwrap_or(("launcher_stop", None));
        let fields = crate::diag::format_exit_fields(first, exit_code);
        let crash_info = if exit_code.is_some_and(|c| c != 0) && !was_stopping {
            let log_dir = self.state.join("prelogin-logs");
            let fresh_crash = fs::symlink_metadata(log_dir.join(crate::diag::CRASH_LOG_FILE))
                .ok()
                .and_then(|m| m.modified().ok())
                .is_some_and(|t| t >= self.started_at);
            let dmp_bytes = fs::symlink_metadata(log_dir.join(crate::diag::CRASH_DMP_FILE))
                .ok()
                .filter(|m| m.is_file())
                .map(|m| m.len())
                .unwrap_or(0);
            format!(" fresh_crash_txt={fresh_crash} crash_dmp_bytes={dmp_bytes}")
        } else {
            String::new()
        };
        crate::diag::record(&self.state, "game_end", &format!("{fields}{crash_info}"));
        let log = self.run.join(LOG_NAME);
        if let Ok(mut file) = fs::OpenOptions::new().append(true).open(&log) {
            let _ = writeln!(
                file,
                "at_utc={} event=launcher_end {fields}{crash_info}",
                crate::diag::utc_stamp()
            );
            drop(file);
            let _ = retain_log(&log, self.run.parent().expect("run parent"));
        }
        let _ = fs::remove_dir_all(&self.run);
    }
}

pub(crate) fn wait_for_exit(child: &mut Child, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Err(_) => return false,
            Ok(None) => {}
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return false;
        }
        thread::sleep(remaining.min(Duration::from_millis(20)));
    }
}

fn stop_wine(wine: &Path, prefix: &Path) {
    let server = wine.with_file_name("wineserver");
    let mut command = Command::new(if server.is_file() {
        server.as_path()
    } else {
        Path::new("wineserver")
    });
    if let Ok(mut child) = command
        .arg("-k")
        .env("WINEPREFIX", prefix)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        && !wait_for_exit(&mut child, Duration::from_secs(2))
    {
        let _ = child.kill();
        if !matches!(child.try_wait(), Ok(Some(_))) {
            thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
}

fn apply_wine_env(command: &mut Command, prefix: &Path, options: LaunchOptions) {
    command.env("WINEPREFIX", prefix);
    if std::env::var_os("WINEDLLOVERRIDES").is_none() {
        let overrides = if options.display_compat {
            "mscoree=d;mshtml=d;winemenubuilder.exe=d"
        } else {
            "mscoree=d;mshtml=d"
        };
        command.env("WINEDLLOVERRIDES", overrides);
    }
    if options.display_compat && std::env::var_os("MESA_EXTENSION_OVERRIDE").is_none() {
        command.env(
            "MESA_EXTENSION_OVERRIDE",
            "-GL_ARB_buffer_storage -GL_EXT_buffer_storage -GL_ARB_map_buffer_range",
        );
    }
    if std::env::var_os("WINEDEBUG").is_none() {
        // Capture fatal SEH/D3D/module/ntdll errors without verbose trace spam.
        command.env("WINEDEBUG", "err+seh,err+d3d,err+module,err+ntdll");
    }
    if options.ime_guard
        && std::env::var_os("KR_PLAYER_KEEP_HOST_IME").is_none_or(|keep| keep != "1")
    {
        command
            .env("XMODIFIERS", "@im=none")
            .env("GTK_IM_MODULE", "xim")
            .env("QT_IM_MODULE", "xim");
    }
}

#[cfg(unix)]
fn prepare_wine_executable(
    wine: &Path,
    prefix: &Path,
    directory: &Path,
    executable: &Path,
    options: LaunchOptions,
) -> io::Result<PathBuf> {
    let drive_c = prefix.join("dosdevices/c:");
    if !drive_c.exists() {
        let mut boot = Command::new(wine);
        boot.arg("wineboot").arg("-u");
        apply_wine_env(&mut boot, prefix, options);
        boot.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = boot.spawn()?;
        if !wait_for_exit(&mut child, Duration::from_secs(90)) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "wineboot timed out",
            ));
        }
    }
    let dosdevices = prefix.join("dosdevices");
    if dosdevices.is_dir() {
        let drive_g = dosdevices.join("g:");
        let _ = fs::remove_file(&drive_g);
        std::os::unix::fs::symlink(directory, &drive_g)?;
        Ok(PathBuf::from(r"G:\CA.exe"))
    } else {
        Ok(executable.to_path_buf())
    }
}

#[cfg(not(unix))]
fn prepare_wine_executable(
    _wine: &Path,
    _prefix: &Path,
    _directory: &Path,
    executable: &Path,
    _options: LaunchOptions,
) -> io::Result<PathBuf> {
    Ok(executable.to_path_buf())
}

fn wine_command(wine: &Path, prefix: &Path, executable: &Path, options: LaunchOptions) -> Command {
    let mut command = Command::new(wine);
    command.arg(executable);
    apply_wine_env(&mut command, prefix, options);
    command
}

// Fixed slots also bound storage if more than one launcher instance completes.
fn retain_log(source: &Path, state: &Path) -> io::Result<()> {
    let directory = state.join("prelogin-logs");
    match fs::create_dir(&directory) {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error),
    }
    if !fs::symlink_metadata(&directory)?.is_dir() {
        return Err(io::Error::other("invalid prelogin log directory"));
    }
    let mut oldest = None;
    for n in 0..PRELOGIN_SLOTS {
        let slot = directory.join(format!("prelogin-{n}.log"));
        let modified = match fs::symlink_metadata(&slot) {
            Ok(meta) if meta.is_file() => meta.modified()?,
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return fs::rename(source, slot);
            }
            Err(error) => return Err(error),
        };
        if oldest.as_ref().is_none_or(|(_, time)| modified < *time) {
            oldest = Some((slot, modified));
        }
    }
    let (slot, _) = oldest.ok_or_else(|| io::Error::other("prelogin log slots unavailable"))?;
    fs::rename(source, slot)
}

fn ready(child: &mut Child, signal: &Path) -> Result<(), StartError> {
    let deadline = Instant::now() + Duration::from_secs(18);
    loop {
        if let Some(exit) = child.try_wait().map_err(|_| StartError::Launch)? {
            return Err(
                if exit.code() == Some(kr_tunnel::prelogin::friends::DIFFERENT_PACKAGE_EXIT) {
                    StartError::Version
                } else {
                    StartError::Launch
                },
            );
        }
        if Instant::now() >= deadline {
            return Err(StartError::Launch);
        }
        if signal.is_file() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn start_inner(
    config: Config,
    language: Language,
    installation_lock: fs::File,
    friends: Option<kr_tunnel::prelogin::friends::Guest>,
) -> Result<Session, StartError> {
    let is_server_mode = friends.is_none();
    let run = config.state.join(format!(
        "run-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| StartError::Launch)?
            .as_nanos()
    ));
    fs::create_dir(&run).map_err(|err| {
        crate::diag::record(&config.state, "game_run_dir_error", &err.to_string());
        StartError::Launch
    })?;
    let signal = run.join("ready");
    let path = run.join("prelogin.json");
    let mut owned = (|| {
        let beat = run.join("beat");
        heartbeat::publish(&beat, 0)?;
        let value = serde_json::json!({
            "server": config.prelogin_server.filter(|_| friends.is_none()),
            "certificate": config.prelogin_certificate.filter(|_| friends.is_none()),
            "relay_bridge": config.prelogin_relay.filter(|_| friends.is_none()),
            "friends": friends,
            "ports": config.ports, "udp_backend": config.udp_backend,
            "cancel_file": run.join("cancel"), "ready_file": signal, "owner_heartbeat": beat,
            "diagnostics": true,
        });
        fs::write(&path, serde_json::to_vec(&value).map_err(io::Error::other)?)?;
        let mut command = Command::new(config.companion);
        command
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        let (job, companion) = {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
            let job = crate::windows_game::JobObject::new()?;
            let companion = job.spawn(&mut command)?;
            (Some(job), companion)
        };
        #[cfg(not(windows))]
        let companion = command.spawn()?;
        Ok::<_, io::Error>(OwnedSession {
            _installation_lock: installation_lock,
            companion,
            game: None,
            wine_runtime: None,
            #[cfg(windows)]
            job,
            #[cfg(windows)]
            ime_guard: None,
            run: run.clone(),
            state: config.state.clone(),
            started_at: SystemTime::now(),
            stopping: false,
            exit: None,
            heartbeat_stop: None,
            heartbeat_thread: None,
            stderr_thread: None,
            game_ended_at: None,
            companion_ended_at: None,
        })
    })()
    .inspect_err(|err| {
        crate::diag::record(
            &config.state,
            "game_companion_spawn_error",
            &err.to_string(),
        );
        let _ = fs::remove_dir_all(&run);
    })
    .map_err(|_| StartError::Launch)?;
    ready(&mut owned.companion, &signal).inspect_err(|err| {
        let code = owned
            .companion
            .try_wait()
            .ok()
            .flatten()
            .and_then(|s| s.code());
        crate::diag::record(
            &config.state,
            "game_companion_ready_error",
            &format!("err={err:?} exit={code:?}"),
        );
        owned.exit = Some(("companion_start", code));
    })?;
    let directory = config.installation.join(language.id());
    let executable = directory.join("CA.exe");
    let (complete, done) = std::sync::mpsc::channel::<()>();
    let beat = owned.run.join("beat");
    let pulse = thread::spawn(move || {
        let mut n = 0u64;
        while done.recv_timeout(Duration::from_millis(250))
            == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        {
            n = n.saturating_add(1);
            let _ = heartbeat::publish(&beat, n);
        }
    });
    owned.heartbeat_stop = Some(complete);
    owned.heartbeat_thread = Some(pulse);
    let wine_runtime = config
        .wine
        .map(|wine| (wine, config.state.join(format!("wine-{}", language.id()))));
    let mut game = if let Some((wine, prefix)) = &wine_runtime {
        let executable = match prepare_wine_executable(
            wine,
            prefix,
            &directory,
            &executable,
            config.launch_options,
        ) {
            Ok(executable) => executable,
            Err(error) => {
                crate::diag::record(&config.state, "wine_prepare_error", &error.to_string());
                return Err(StartError::Launch);
            }
        };
        wine_command(wine, prefix, &executable, config.launch_options)
    } else {
        #[cfg(windows)]
        {
            let high_dpi = config.launch_options.display_compat;
            crate::windows_game::prepare_compat_layer(&executable, high_dpi);
            let mut game = Command::new(&executable);
            game.env(
                "__COMPAT_LAYER",
                if high_dpi {
                    "RunAsInvoker HIGHDPIAWARE"
                } else {
                    "RunAsInvoker"
                },
            );
            game
        }
        #[cfg(not(windows))]
        {
            Command::new(&executable)
        }
    };
    let save_path = config.state.join("window_size.txt");
    game.env(
        "LANBOOM_DISPLAY",
        config.launch_options.display_mode.env_value(),
    );
    if wine_runtime.is_some() {
        game.env(
            "LANBOOM_DISPLAY_SAVE",
            format!("Z:{}", save_path.display().to_string().replace('/', "\\")),
        );
    } else {
        game.env("LANBOOM_DISPLAY_SAVE", &save_path);
    }
    let register_trigger = config.state.join("open_register.trigger");
    let _ = fs::remove_file(&register_trigger);
    if is_server_mode {
        if wine_runtime.is_some() {
            game.env(
                "LANBOOM_OPEN_REGISTER_FILE",
                format!(
                    "Z:{}",
                    register_trigger.display().to_string().replace('/', "\\")
                ),
            );
        } else {
            game.env("LANBOOM_OPEN_REGISTER_FILE", &register_trigger);
        }
    }
    if let Ok((crash_txt, crash_dmp)) = crate::diag::prepare_crash_artifacts(&config.state) {
        if wine_runtime.is_some() {
            game.env(
                "LANBOOM_CRASH_LOG",
                format!("Z:{}", crash_txt.display().to_string().replace('/', "\\")),
            );
            game.env(
                "LANBOOM_CRASH_DMP",
                format!("Z:{}", crash_dmp.display().to_string().replace('/', "\\")),
            );
        } else {
            game.env("LANBOOM_CRASH_LOG", &crash_txt);
            game.env("LANBOOM_CRASH_DMP", &crash_dmp);
        }
    } else {
        crate::diag::record(
            &config.state,
            "crash_artifact_prepare_error",
            "rotation_failed",
        );
    }
    let wine_stderr_path = if wine_runtime.is_some() {
        match crate::diag::rotate_wine_log(&config.state) {
            Ok(path) => Some(path),
            Err(error) => {
                crate::diag::record(&config.state, "wine_log_prepare_error", &error.to_string());
                None
            }
        }
    } else {
        None
    };
    game.arg("multiserveridx:0")
        .current_dir(&directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(if wine_stderr_path.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    #[cfg(windows)]
    let child = owned
        .job
        .as_ref()
        .expect("owned Windows job")
        .spawn(&mut game);
    #[cfg(not(windows))]
    let child = game.spawn();
    if let Err(error) = &child {
        crate::diag::record(
            &config.state,
            "game_spawn_error",
            &format!("err={error} raw={:?}", error.raw_os_error()),
        );
        owned.exit = Some(("game_start", error.raw_os_error()));
    } else {
        crate::diag::record(
            &config.state,
            "game_started",
            &format!("lang={} friends={}", language.id(), friends.is_some()),
        );
    }
    let mut child = child.map_err(|_| StartError::Launch)?;
    if let Some(path) = wine_stderr_path {
        owned.stderr_thread =
            crate::diag::spawn_bounded_stderr_writer(&mut child, path, crate::diag::WINE_LOG_LIMIT);
    }
    #[cfg(windows)]
    if config.launch_options.ime_guard && wine_runtime.is_none() {
        match crate::windows_game::ImeGuard::start(&child) {
            Ok(guard) => owned.ime_guard = Some(guard),
            Err(error) => crate::diag::record(&config.state, "game_ime_error", &error.to_string()),
        }
    }
    owned.game = Some(child);
    owned.wine_runtime = wine_runtime;
    Ok(Session(Arc::new(Mutex::new(owned))))
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum StartError {
    Integrity,
    WritableFiles,
    Launch,
    Version,
}

pub(crate) fn start(config: Config, language: Language) -> Result<Session, StartError> {
    start_mode(config, language, None)
}

pub(crate) fn start_mode(
    config: Config,
    language: Language,
    friends: Option<kr_tunnel::prelogin::friends::Guest>,
) -> Result<Session, StartError> {
    let lock = kr_player::lock_installation(&config.installation).map_err(|err| {
        crate::diag::record(&config.state, "game_lock_error", &err.to_string());
        StartError::WritableFiles
    })?;
    kr_player::prepare_language(
        &config.bundle,
        &config.manifest_sha256,
        &config.installation,
        language.id(),
    )
    .map_err(|error| {
        crate::diag::record(
            &config.state,
            "game_prepare_error",
            &format!("lang={} err={error:?}", language.id()),
        );
        match error {
            kr_player::PreparationError::Integrity => StartError::Integrity,
            kr_player::PreparationError::WritableFiles => StartError::WritableFiles,
        }
    })?;
    start_inner(config, language, lock, friends)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_accepts_package_preflight_pins() {
        let config = serde_json::json!({
            "companion": "kr-prelogin.exe",
            "ports": [3838, 3858],
            "bundle": ".",
            "manifest_sha256": "0".repeat(64),
            "installation": "game",
            "state": "state",
            "friends": {
                "package": "friends-server",
                "manifest_sha256": "1".repeat(64),
                "python": "friends-python/python.exe"
            },
            "file_hashes": {"manifest.json": {"bytes": 42, "sha256": "0".repeat(64)}}
        });
        let parsed = serde_json::from_value::<Config>(config.clone()).unwrap();
        assert!(parsed.friends.is_some());
        assert!(parsed.launch_options.display_compat);
        assert!(parsed.launch_options.ime_guard);
        let mut typo = config;
        typo["file_hashess"] = serde_json::json!({});
        assert!(serde_json::from_value::<Config>(typo).is_err());
    }

    #[test]
    fn wine_environment_disables_mono_gecko_and_optional_menu_builder() {
        let mut command = Command::new("wine");
        apply_wine_env(
            &mut command,
            Path::new("/tmp/prefix"),
            LaunchOptions {
                display_compat: true,
                ime_guard: false,
                ..LaunchOptions::default()
            },
        );
        let values = command
            .get_envs()
            .filter_map(|(key, value)| Some((key.to_str()?, value?.to_str()?)))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(
            values.get("WINEDLLOVERRIDES"),
            Some(&"mscoree=d;mshtml=d;winemenubuilder.exe=d")
        );
        assert_eq!(
            values.get("MESA_EXTENSION_OVERRIDE"),
            Some(&"-GL_ARB_buffer_storage -GL_EXT_buffer_storage -GL_ARB_map_buffer_range")
        );
        assert_eq!(
            values.get("WINEDEBUG"),
            Some(&"err+seh,err+d3d,err+module,err+ntdll")
        );

        let mut command = Command::new("wine");
        apply_wine_env(
            &mut command,
            Path::new("/tmp/prefix"),
            LaunchOptions {
                display_compat: false,
                ime_guard: false,
                ..LaunchOptions::default()
            },
        );
        let values = command
            .get_envs()
            .filter_map(|(key, value)| Some((key.to_str()?, value?.to_str()?)))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(values.get("WINEDLLOVERRIDES"), Some(&"mscoree=d;mshtml=d"));
        assert!(!values.contains_key("MESA_EXTENSION_OVERRIDE"));
    }

    #[test]
    fn display_mode_env_values_and_serde_roundtrip() {
        for (mode, expected) in [
            (DisplayMode::Auto, "auto"),
            (DisplayMode::Scale1x, "800x600"),
            (DisplayMode::Scale1_5x, "1200x900"),
            (DisplayMode::Scale2x, "1600x1200"),
            (DisplayMode::Borderless, "borderless"),
        ] {
            assert_eq!(mode.env_value(), expected);
            let raw = serde_json::to_string(&mode).unwrap();
            let parsed: DisplayMode = serde_json::from_str(&raw).unwrap();
            assert_eq!(parsed, mode);
        }
    }

    #[cfg(unix)]
    #[test]
    fn prepare_wine_executable_bootstraps_unicode_prefix_and_uses_drive_g() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!(
            "kr-player-wine-prepare-{}-{:x}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let prefix = root.join("prefix");
        let directory = root.join("Thư mục Tiếng Việt");
        fs::create_dir_all(&directory).unwrap();
        let wine = root.join("wine");
        fs::write(
            &wine,
            "#!/bin/sh\nmkdir -p \"$WINEPREFIX/dosdevices\"\nmkdir -p \"$WINEPREFIX/drive_c\"\nln -s \"$WINEPREFIX/drive_c\" \"$WINEPREFIX/dosdevices/c:\"\nprintf '%s %s' \"$1\" \"$2\" > \"$WINEPREFIX/boot-args\"\n",
        )
        .unwrap();
        fs::set_permissions(&wine, fs::Permissions::from_mode(0o700)).unwrap();
        let executable = directory.join("CA.exe");
        let result = prepare_wine_executable(
            &wine,
            &prefix,
            &directory,
            &executable,
            LaunchOptions::default(),
        )
        .unwrap();
        assert_eq!(result, PathBuf::from(r"G:\CA.exe"));
        assert_eq!(
            fs::read_link(prefix.join("dosdevices/g:")).unwrap(),
            directory
        );
        assert!(prefix.join("dosdevices/c:").exists());
        assert_eq!(
            fs::read_to_string(prefix.join("boot-args")).unwrap(),
            "wineboot -u"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn wineserver_teardown_targets_the_session_prefix() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "kr-player-wine cleanup-{}-{:x}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let prefix = root.join("Wine prefix Tiếng Việt");
        fs::create_dir_all(&prefix).unwrap();
        let wineserver = root.join("wineserver");
        fs::write(
            &wineserver,
            "#!/bin/sh\nprintf '%s' \"$1\" > \"$WINEPREFIX/stopped\"\n",
        )
        .unwrap();
        fs::set_permissions(&wineserver, fs::Permissions::from_mode(0o700)).unwrap();
        stop_wine(&root.join("wine"), &prefix);
        assert_eq!(fs::read_to_string(prefix.join("stopped")).unwrap(), "-k");
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn companion_failure_only_allows_a_clean_game_exit_within_grace() {
        for (case, code, expected) in [
            ("normal", 0, End::Stopped),
            ("crash", 1, End::Failed),
            ("stuck", 0, End::Failed),
        ] {
            let run =
                std::env::temp_dir().join(format!("kr-player-exit-{case}-{}", std::process::id()));
            fs::create_dir(&run).unwrap();
            // Keep the game alive until the test closes stdin, regardless of
            // scheduling order on CI. The companion has already exited.
            let game = Command::new("sh")
                .args(["-c", &format!("read line; exit {code}")])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let mut session = OwnedSession {
                _installation_lock: fs::File::open(&run).unwrap(),
                companion: Command::new("false").spawn().unwrap(),
                game: Some(game),
                wine_runtime: None,
                state: run.clone(),
                run,
                started_at: SystemTime::now(),
                stopping: false,
                exit: None,
                heartbeat_stop: None,
                heartbeat_thread: None,
                stderr_thread: None,
                game_ended_at: None,
                companion_ended_at: None,
            };
            session.companion.wait().unwrap();
            assert!(session.poll().is_none());
            if case == "stuck" {
                session.companion_ended_at = Some(Instant::now() - Duration::from_secs(3));
            } else {
                session.game.as_mut().unwrap().wait().unwrap();
            }
            assert!(session.poll() == Some(expected), "{case}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn server_mode_starts_companion_before_game() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "kr-player-server-start-{}-{:x}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("install/vi")).unwrap();
        fs::create_dir_all(root.join("state")).unwrap();
        let companion = root.join("companion.py");
        fs::write(
            &companion,
            "#!/usr/bin/env python3\nimport json,pathlib,sys,time\nr=json.loads(pathlib.Path(sys.argv[1]).read_text())\npathlib.Path(r['ready_file']).touch()\ntime.sleep(5)\n",
        )
        .unwrap();
        let game = root.join("install/vi/CA.exe");
        fs::write(
            &game,
            "#!/bin/sh\nprintf started > game-started\nexec sleep 5\n",
        )
        .unwrap();
        for path in [&companion, &game] {
            let mut permissions = fs::metadata(path).unwrap().permissions();
            permissions.set_mode(0o700);
            fs::set_permissions(path, permissions).unwrap();
        }
        let certificate = root.join("certificate.der");
        fs::write(&certificate, [0u8]).unwrap();
        let config = Config {
            server: Some("127.0.0.1:3808".parse().unwrap()),
            certificate: Some(certificate.clone()),
            server_name: None,
            release_url: None,
            web_shop_url: None,
            prelogin_server: Some("127.0.0.1:49652".parse().unwrap()),
            prelogin_certificate: Some(certificate),
            prelogin_relay: None,
            companion,
            ports: vec![3808],
            bundle: root.clone(),
            manifest_sha256: "0".repeat(64),
            _file_hashes: None,
            installation: root.join("install"),
            state: root.join("state"),
            wine: None,
            launch_options: LaunchOptions::default(),
            udp_backend: kr_tunnel::UdpBackend::default(),
            friends: None,
            friends_directory: Vec::new(),
        };
        let lock = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(root.join("state/lock"))
            .unwrap();
        let session = match start_inner(config, Language::Vi, lock, None) {
            Ok(session) => session,
            Err(_) => panic!("server-mode companion did not become ready"),
        };
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            fs::read_to_string(root.join("install/vi/game-started")).unwrap(),
            "started"
        );
        drop(session);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn completed_log_rotation_is_bounded_and_preserves_latest_log() {
        let root = std::env::temp_dir().join(format!(
            "kr-player-logs-{}-{:x}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let log = root.join(LOG_NAME);
        for n in 0..PRELOGIN_SLOTS + 3 {
            fs::write(&log, n.to_string()).unwrap();
            retain_log(&log, &root).unwrap();
            assert!(!log.exists());
        }
        let archive = fs::read_dir(root.join("prelogin-logs"))
            .unwrap()
            .collect::<io::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(archive.len(), PRELOGIN_SLOTS);
        assert!(
            archive
                .iter()
                .any(|e| fs::read_to_string(e.path()).unwrap() == (PRELOGIN_SLOTS + 2).to_string())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn web_shop_url_requires_concrete_loopback_or_ipv4_http_origin() {
        let with_url = |url: Option<&str>| Config {
            web_shop_url: url.map(str::to_owned),
            ..Config::test_tls_config(None, None)
        };
        assert_eq!(with_url(None).web_shop_url(), None);
        assert_eq!(
            with_url(Some("http://127.0.0.1:8080/")).web_shop_url(),
            Some("http://127.0.0.1:8080/")
        );
        assert_eq!(
            with_url(Some("http://10.77.0.1:8081")).web_shop_url(),
            Some("http://10.77.0.1:8081")
        );
        for bad in [
            "https://127.0.0.1:8080/",
            "http://0.0.0.0:8080/",
            "http://127.0.0.1:0/",
            "http://224.0.0.1:8080/",
            "http://127.0.0.1:8080/shop",
            "http://127.0.0.1:8080?x=1",
            "http://user@127.0.0.1:8080/",
            " http://127.0.0.1:8080/",
            "http://localhost:8080/",
        ] {
            assert_eq!(with_url(Some(bad)).web_shop_url(), None, "{bad}");
        }
    }
}
