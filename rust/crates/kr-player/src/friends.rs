//! Launcher ownership for the O1 service, room endpoint, and companion recipe.
use crate::{game, strings::Copy};
use kr_p2p::{
    Endpoint, Invite,
    directory::{self, DEFAULT_RELAYS, RoomInput, parse_room_input},
    room::{self, Discovery, LanProbe, Route},
};
use kr_tunnel::prelogin::{
    friends::{self, Gateway, Guest},
    heartbeat,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io,
    net::{Ipv4Addr, SocketAddrV4},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) enum BotMode {
    #[serde(rename = "off")]
    Off,
    #[default]
    #[serde(rename = "full")]
    Full,
    #[serde(rename = "room-only")]
    RoomOnly,
}

impl BotMode {
    pub const ALL: [Self; 3] = [Self::Full, Self::RoomOnly, Self::Off];

    pub const fn as_cli(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Full => "full",
            Self::RoomOnly => "room-only",
        }
    }

    pub const fn copy(self) -> Copy {
        match self {
            Self::Off => Copy::BotModeOff,
            Self::Full => Copy::BotModeFull,
            Self::RoomOnly => Copy::BotModeRoomOnly,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(try_from = "u8", into = "u8")]
pub(crate) enum InitialBots {
    #[default]
    Zero,
    One,
    Three,
    Seven,
}

impl InitialBots {
    pub const ALL: [Self; 4] = [Self::Zero, Self::One, Self::Three, Self::Seven];

    pub const fn count(self) -> u8 {
        match self {
            Self::Zero => 0,
            Self::One => 1,
            Self::Three => 3,
            Self::Seven => 7,
        }
    }

    pub const fn as_cli(self) -> &'static str {
        match self {
            Self::Zero => "0",
            Self::One => "1",
            Self::Three => "3",
            Self::Seven => "7",
        }
    }
}

impl From<InitialBots> for u8 {
    fn from(value: InitialBots) -> Self {
        value.count()
    }
}

impl TryFrom<u8> for InitialBots {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Zero),
            1 => Ok(Self::One),
            3 => Ok(Self::Three),
            7 => Ok(Self::Seven),
            _ => Err("unsupported initial bot count preset"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum BotDifficulty {
    Easy,
    #[default]
    Normal,
    Hard,
    Pro,
}

impl BotDifficulty {
    pub const ALL: [Self; 4] = [Self::Easy, Self::Normal, Self::Hard, Self::Pro];

    pub const fn as_cli(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Normal => "normal",
            Self::Hard => "hard",
            Self::Pro => "pro",
        }
    }

    pub const fn copy(self) -> Copy {
        match self {
            Self::Easy => Copy::BotDiffEasy,
            Self::Normal => Copy::BotDiffNormal,
            Self::Hard => Copy::BotDiffHard,
            Self::Pro => Copy::BotDiffPro,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct BotOptions {
    #[serde(default)]
    pub mode: BotMode,
    #[serde(default)]
    pub initial_bots: InitialBots,
    #[serde(default)]
    pub difficulty: BotDifficulty,
}

impl BotOptions {
    pub const fn cli_args(self) -> [&'static str; 6] {
        [
            "--bot-mode",
            self.mode.as_cli(),
            "--initial-bots",
            if matches!(self.mode, BotMode::Off) {
                "0"
            } else {
                self.initial_bots.as_cli()
            },
            "--bot-difficulty",
            self.difficulty.as_cli(),
        ]
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    package: PathBuf,
    manifest_sha256: String,
    python: PathBuf,
}

impl Config {
    pub fn resolve(&mut self, root: &Path) -> io::Result<()> {
        fingerprint(&self.manifest_sha256)?;
        for path in [&mut self.package, &mut self.python] {
            if !path.is_absolute() {
                *path = root.join(&*path);
            }
            *path = path.canonicalize()?;
        }
        Ok(())
    }
}

fn fingerprint(value: &str) -> io::Result<[u8; 32]> {
    if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::other("package fingerprint"));
    }
    let mut hash = [0; 32];
    for (index, byte) in hash.iter_mut().enumerate() {
        *byte =
            u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).map_err(io::Error::other)?;
    }
    Ok(hash)
}

pub(crate) fn guest(config: &game::Config, route: Route, name: String) -> io::Result<Guest> {
    Ok(Guest {
        code: Invite::room(route.node).to_string(),
        route,
        package: fingerprint(&config.manifest_sha256)?,
        name,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Prepared {
    config: PathBuf,
    out: PathBuf,
    address: SocketAddrV4,
    certificate: PathBuf,
    ports: Vec<u16>,
}

fn hidden(executable: &Path) -> Command {
    let mut command = Command::new(executable);
    command.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

struct Service {
    child: Option<Child>,
    lock: Option<File>,
    #[cfg(windows)]
    job: Option<crate::windows_game::JobObject>,
    beat: PathBuf,
    heartbeat_stop: Option<std::sync::mpsc::Sender<()>>,
    heartbeat_thread: Option<thread::JoinHandle<()>>,
}
impl Service {
    fn spawn(command: &mut Command, lock: File, beat: PathBuf) -> io::Result<Self> {
        #[cfg(windows)]
        let (job, child) = {
            let job = crate::windows_game::JobObject::new()?;
            let child = job.spawn(command)?;
            (Some(job), child)
        };
        #[cfg(not(windows))]
        let child = command.spawn()?;
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let beat_path = beat.clone();
        let heartbeat_thread = thread::spawn(move || {
            let mut tick = 0u64;
            while stop_rx.recv_timeout(Duration::from_millis(250))
                == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            {
                tick = tick.saturating_add(1);
                let _ = heartbeat::publish(&beat_path, tick);
            }
        });
        Ok(Self {
            child: Some(child),
            lock: Some(lock),
            #[cfg(windows)]
            job,
            beat,
            heartbeat_stop: Some(stop_tx),
            heartbeat_thread: Some(heartbeat_thread),
        })
    }

    fn check(&mut self) -> io::Result<()> {
        let child = self.child.as_mut().expect("owned child");
        if child.try_wait()?.is_some() {
            return Err(io::Error::other("friends server exited"));
        }
        Ok(())
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        drop(self.heartbeat_stop.take());
        if let Some(handle) = self.heartbeat_thread.take() {
            let _ = handle.join();
        }
        let _ = fs::write(self.beat.with_extension("cancel"), []);
        if let Some(mut child) = self.child.take() {
            let grace = Duration::from_millis(500);
            let exited = game::wait_for_exit(&mut child, grace);
            if !exited {
                let _ = child.kill();
            }
            #[cfg(windows)]
            drop(self.job.take());
            if !exited && !game::wait_for_exit(&mut child, grace) {
                let lock = self.lock.take();
                thread::spawn(move || {
                    let _ = child.wait();
                    drop(lock);
                });
            }
        }
    }
}

fn prepare(
    cfg: &game::Config,
    shop_lang: &'static str,
    bots: BotOptions,
) -> io::Result<(Service, Gateway)> {
    let spec = cfg
        .friends
        .as_ref()
        .ok_or_else(|| io::Error::other("no O1 server in package"))?;
    let (value, service) = {
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(cfg.state.join("friends.lock"))?;
        lock.try_lock().map_err(io::Error::other)?;
        let output = hidden(&spec.python)
            .current_dir(&spec.package)
            .arg("-I")
            .arg("-B")
            .arg(spec.package.join("kr-package.py"))
            .arg("prepare-friends")
            .arg("--manifest-sha256")
            .arg(&spec.manifest_sha256)
            .arg("--state")
            .arg(cfg.state.join("friends-data"))
            .arg("--game-dir")
            .arg(&cfg.bundle)
            .arg("--player-manifest-sha256")
            .arg(&cfg.manifest_sha256)
            .arg("--shop-lang")
            .arg(shop_lang)
            .args(bots.cli_args())
            .stderr(Stdio::piped())
            .output()?;
        if !output.status.success() || output.stdout.len() > 16384 {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let tail = stderr.trim();
            let tail = tail
                .char_indices()
                .rev()
                .nth(239)
                .map_or(tail, |(idx, _)| &tail[idx..]);
            return Err(io::Error::other(format!(
                "friends server setup (exit={:?}): {tail}",
                output.status.code()
            )));
        }
        let value: Prepared = serde_json::from_slice(&output.stdout)?;
        if value.ports != cfg.ports || !value.address.ip().is_loopback() {
            return Err(io::Error::other("friends server port mismatch"));
        }
        let parent = value
            .out
            .parent()
            .ok_or_else(|| io::Error::other("friends run directory"))?;
        let beat = parent.join("owner.beat");
        heartbeat::publish(&beat, 0)?;
        let mut command = hidden(&spec.package.join(if cfg!(windows) {
            "bin/kr-service.exe"
        } else {
            "bin/kr-service"
        }));
        command
            .current_dir(&spec.package)
            .env("BOOM_SHOP_LANG", shop_lang)
            .env("BOOM_BOT_LANG", shop_lang)
            .arg("--config")
            .arg(&value.config)
            .arg("--out")
            .arg(&value.out)
            .arg("--owner-heartbeat")
            .arg(&beat)
            .stdout(Stdio::null());
        (value, Service::spawn(&mut command, lock, beat)?)
    };
    let mut service = service;
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        service.check()?;
        if fs::read(value.out.join("service-state.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|state| state["ready"] == true && state["stopped"] == false)
        {
            break;
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other("friends server startup deadline"));
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok((
        service,
        Gateway {
            server: value.address,
            certificate: fs::read(value.certificate)?,
            ports: value.ports,
            package: fingerprint(&cfg.manifest_sha256)?,
            backend: cfg.udp_backend,
        },
    ))
}

#[derive(Clone)]
pub(crate) struct Host(Arc<OwnedHost>);
struct OwnedHost {
    pub route: Route,
    service: Mutex<Service>,
    endpoint: Endpoint,
    gateway: tokio::task::JoinHandle<io::Result<()>>,
    _discovery: Option<Discovery>,
    _lan_probe: Option<LanProbe>,
    directory: Option<tokio::task::JoinHandle<io::Result<()>>>,
}
impl Drop for OwnedHost {
    fn drop(&mut self) {
        self.gateway.abort();
        if let Some(task) = &self.directory {
            task.abort();
        }
        let endpoint = self.endpoint.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                endpoint.close().await;
            });
        }
    }
}
impl Host {
    pub fn route(&self) -> Route {
        self.0.route.clone()
    }
    pub fn code(&self) -> String {
        Invite::room(self.0.route.node).to_string()
    }
    pub fn direct_code(&self) -> Option<String> {
        if let Some(probe) = &self.0._lan_probe
            && let Some(lan) = self.0.route.lan_invite(probe.port())
        {
            return Some(lan.to_string());
        }
        self.0
            .route
            .direct_invite()
            .map(|direct| direct.to_string())
    }
    pub fn healthy(&self) -> bool {
        !self.0.gateway.is_finished()
            && self
                .0
                .service
                .lock()
                .is_ok_and(|mut service| service.check().is_ok())
    }
}

pub(crate) async fn host(
    cfg: game::Config,
    name: String,
    shop_lang: &'static str,
    bots: BotOptions,
) -> io::Result<Host> {
    let relays = cfg.friends_directory.clone();
    let (service, gateway) = tokio::task::spawn_blocking(move || prepare(&cfg, shop_lang, bots))
        .await
        .map_err(io::Error::other)??;
    let endpoint = room::endpoint(!relays.is_empty()).await?;
    let port = endpoint
        .bound_sockets()
        .into_iter()
        .find(|addr| addr.is_ipv4())
        .ok_or_else(|| io::Error::other("no IPv4 room socket"))?
        .port();
    let node = endpoint.id();
    let mut addresses = vec![(Ipv4Addr::LOCALHOST, port).into()];
    if let Some(ip) = room::primary_lan_ipv4().filter(|ip| !ip.is_loopback()) {
        addresses.push((ip, port).into());
    }
    let discovery = Discovery::new()
        .and_then(|discovery| {
            discovery.advertise_host(node, port, &name)?;
            Ok(discovery)
        })
        .ok();
    let lan_probe = LanProbe::bind(node, port).await.ok();
    let task = tokio::spawn(friends::serve(endpoint.clone(), gateway));
    let directory =
        (!relays.is_empty()).then(|| tokio::spawn(directory::publish(endpoint.clone(), relays)));
    Ok(Host(Arc::new(OwnedHost {
        route: Route {
            node,
            addresses,
            relay: None,
        },
        service: Mutex::new(service),
        endpoint,
        gateway: task,
        _discovery: discovery,
        _lan_probe: lan_probe,
        directory,
    })))
}

pub(crate) async fn discover() -> io::Result<Vec<room::DiscoveredRoom>> {
    Discovery::new()?.named_rooms(Duration::from_secs(2)).await
}

pub(crate) async fn resolve_code(input: &str, relays: Vec<String>) -> Option<Route> {
    let code = match parse_room_input(input).ok()? {
        RoomInput::Direct(direct) => return Some(Route::from_direct_invite(&direct)),
        RoomInput::Lan(lan) => return LanProbe::resolve(&lan).await.ok(),
        RoomInput::Room(code) => code,
    };
    let lan = discover().await.ok().and_then(|rooms| {
        rooms
            .into_iter()
            .map(|room| room.route)
            .find(|route| code.matches_node(route.node))
    });
    if lan.is_some() {
        return lan;
    }
    let effective_relays = if relays.is_empty() {
        DEFAULT_RELAYS.iter().map(|s| (*s).to_owned()).collect()
    } else {
        relays
    };
    directory::resolve(&code, &effective_relays).await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    const TEST_ROOT: &str = "KR_PLAYER_TEST_FRIENDS_CHILD_ROOT";

    #[test]
    fn direct_resolution_is_ready_without_a_runtime() {
        use std::{
            future::Future,
            task::{Context, Poll, Waker},
        };
        let node = kr_p2p::SecretKey::generate().public();
        let addr: SocketAddrV4 = "192.0.2.42:3210".parse().unwrap();
        let code = kr_p2p::DirectRoomInvite::new(node, addr)
            .unwrap()
            .to_string();
        let mut future = std::pin::pin!(resolve_code(&code, Vec::new()));
        let Poll::Ready(Some(route)) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("a direct code must resolve on the first poll");
        };
        assert_eq!(route.node, node);
        assert_eq!(route.addresses, [std::net::SocketAddr::V4(addr)]);
        assert!(route.relay.is_none());
    }

    #[tokio::test]
    async fn host_shares_a_direct_code_for_its_lan_address() {
        let root = test_root();
        let endpoint = room::endpoint(false).await.unwrap();
        let node = endpoint.id();
        let addr: SocketAddrV4 = "192.0.2.42:3210".parse().unwrap();
        let host = Host(Arc::new(OwnedHost {
            route: Route {
                node,
                addresses: vec![(Ipv4Addr::LOCALHOST, addr.port()).into(), addr.into()],
                relay: None,
            },
            service: Mutex::new(Service {
                child: None,
                lock: None,
                #[cfg(windows)]
                job: None,
                beat: root.join("owner.beat"),
                heartbeat_stop: None,
                heartbeat_thread: None,
            }),
            endpoint,
            gateway: tokio::spawn(std::future::pending()),
            _discovery: None,
            _lan_probe: None,
            directory: None,
        }));
        let code = host.direct_code().expect("host has a LAN address");
        assert!(code.starts_with("O1D-1-"));
        assert_eq!(
            parse_room_input(&code),
            Ok(RoomInput::Direct(
                kr_p2p::DirectRoomInvite::new(node, addr).unwrap()
            ))
        );
        assert_eq!(
            parse_room_input(&host.code()),
            Ok(RoomInput::Room(Invite::room(node)))
        );
        drop(host);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn room_code_parser_rejects_server_codes_and_garbage() {
        let node = kr_p2p::SecretKey::generate().public();
        let server = Invite::server(node, b"DER").to_string();
        let sv = Invite::server(node, b"DER")
            .server_short()
            .unwrap()
            .to_string();
        for code in [&server, &sv, "garbage", "O1D-1-garbage", "LAN-garbage"] {
            assert_eq!(parse_room_input(code), Err(kr_p2p::CodeError::Format));
        }
        assert_eq!(
            parse_room_input("O1D-2-abc"),
            Err(kr_p2p::CodeError::Version(2))
        );
    }

    fn open_lock(path: &Path) -> File {
        fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)
            .unwrap()
    }

    #[test]
    fn loopback_child() {
        let Some(root) = std::env::var_os(TEST_ROOT).map(PathBuf::from) else {
            return;
        };
        let lock = open_lock(&root.join("child.lock"));
        lock.try_lock().unwrap();
        let listener = TcpListener::bind(std::env::var("KR_PLAYER_TEST_LISTEN").unwrap()).unwrap();
        fs::write(
            root.join("listening"),
            listener.local_addr().unwrap().to_string(),
        )
        .unwrap();
        let forced = std::env::var_os("KR_PLAYER_TEST_FORCE_STOP").is_some();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && (forced || !root.join("owner.cancel").is_file()) {
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn test_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "kr-player-friends-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    #[test]
    fn service_drop_releases_same_loopback_port_and_locks_ten_times() {
        let root = test_root();
        let ready = root.join("listening");
        let mut listen = "127.0.0.1:0".to_owned();
        for cycle in 0..10 {
            let files = ("launcher.lock", "child.lock");
            let lock = open_lock(&root.join(files.0));
            lock.try_lock().unwrap();
            let mut command = hidden(&std::env::current_exe().unwrap());
            command
                .args(["--exact", "friends::tests::loopback_child"])
                .env(TEST_ROOT, &root)
                .env("KR_PLAYER_TEST_LISTEN", &listen)
                .stdout(Stdio::null());
            if cycle == 4 {
                command.env("KR_PLAYER_TEST_FORCE_STOP", "1");
            }
            let mut service = Service::spawn(&mut command, lock, root.join("owner.beat")).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            listen = loop {
                service.check().expect("test service is alive");
                if let Ok(addr) = fs::read_to_string(&ready)
                    && addr
                        .parse::<SocketAddrV4>()
                        .is_ok_and(|addr| addr.port() != 0)
                {
                    break addr;
                }
                assert!(Instant::now() < deadline, "service listener did not start");
                thread::sleep(Duration::from_millis(5));
            };
            assert!(TcpListener::bind(&listen).is_err());
            assert!(open_lock(&root.join(files.1)).try_lock().is_err());
            drop(service);
            assert!(root.join("owner.cancel").is_file());
            let listener = TcpListener::bind(&listen).expect("port was released synchronously");
            assert_eq!(listener.local_addr().unwrap().to_string(), listen);
            for name in [files.0, files.1] {
                let lock_deadline = Instant::now() + Duration::from_millis(200);
                loop {
                    if open_lock(&root.join(name)).try_lock().is_ok() {
                        break;
                    }
                    assert!(Instant::now() < lock_deadline, "{name}");
                    thread::sleep(Duration::from_millis(5));
                }
            }
            fs::remove_file(root.join("owner.cancel")).unwrap();
            fs::remove_file(&ready).unwrap();
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bot_options_default_serialize_and_emit_expected_prepare_friends_cli_args() {
        let defaults = BotOptions::default();
        assert_eq!(
            defaults.cli_args(),
            [
                "--bot-mode",
                "full",
                "--initial-bots",
                "0",
                "--bot-difficulty",
                "normal"
            ]
        );

        let room_only = BotOptions {
            mode: BotMode::RoomOnly,
            initial_bots: InitialBots::Three,
            difficulty: BotDifficulty::Hard,
        };
        assert_eq!(
            room_only.cli_args(),
            [
                "--bot-mode",
                "room-only",
                "--initial-bots",
                "3",
                "--bot-difficulty",
                "hard"
            ]
        );
        let json = serde_json::to_string(&room_only).unwrap();
        assert_eq!(
            serde_json::from_str::<BotOptions>(&json).unwrap(),
            room_only
        );

        // Turning Bot AI off forces --initial-bots 0 on the CLI even if a preset was previously saved.
        let off = BotOptions {
            mode: BotMode::Off,
            initial_bots: InitialBots::Seven,
            difficulty: BotDifficulty::Pro,
        };
        assert_eq!(
            off.cli_args(),
            [
                "--bot-mode",
                "off",
                "--initial-bots",
                "0",
                "--bot-difficulty",
                "pro"
            ]
        );
    }

    #[test]
    fn bot_ai_strings_are_populated_across_vi_en_and_ko() {
        use crate::strings::Language;
        for lang in Language::ALL {
            for key in [Copy::BotAi, Copy::BotInitialCount, Copy::BotDifficulty] {
                assert!(!lang.get(key).trim().is_empty());
            }
            for mode in BotMode::ALL {
                assert!(!lang.get(mode.copy()).trim().is_empty());
            }
            for diff in BotDifficulty::ALL {
                assert!(!lang.get(diff.copy()).trim().is_empty());
            }
        }
    }
}
