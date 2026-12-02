//! Launcher ownership for the O1 service, room endpoint, and companion recipe.
use crate::game;
use kr_p2p::{
    Endpoint, Invite,
    room::{self, Discovery, Route},
};
use kr_tunnel::prelogin::{
    friends::{self, Gateway, Guest},
    heartbeat,
};
use serde::Deserialize;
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
    tick: u64,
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
        Ok(Self {
            child: Some(child),
            lock: Some(lock),
            #[cfg(windows)]
            job,
            beat,
            tick: 0,
        })
    }

    fn check(&mut self) -> io::Result<()> {
        let child = self.child.as_mut().expect("owned child");
        if child.try_wait()?.is_some() {
            return Err(io::Error::other("friends server exited"));
        }
        self.tick += 1;
        heartbeat::publish(&self.beat, self.tick)
    }
}
impl Drop for Service {
    fn drop(&mut self) {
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

fn prepare(cfg: &game::Config) -> io::Result<(Service, Gateway)> {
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
    pub fn healthy(&self) -> bool {
        !self.0.gateway.is_finished()
            && self
                .0
                .service
                .lock()
                .is_ok_and(|mut service| service.check().is_ok())
    }
}

pub(crate) async fn host(cfg: game::Config, name: String) -> io::Result<Host> {
    let relays = cfg.friends_directory.clone();
    let (service, gateway) = tokio::task::spawn_blocking(move || prepare(&cfg))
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
    let discovery = Discovery::new()
        .and_then(|discovery| {
            discovery.advertise_host(node, port, &name)?;
            Ok(discovery)
        })
        .ok();
    let task = tokio::spawn(friends::serve(endpoint.clone(), gateway));
    let directory = (!relays.is_empty())
        .then(|| tokio::spawn(kr_p2p::directory::publish(endpoint.clone(), relays)));
    Ok(Host(Arc::new(OwnedHost {
        route: Route {
            node,
            addresses: vec![(Ipv4Addr::LOCALHOST, port).into()],
            relay: None,
        },
        service: Mutex::new(service),
        endpoint,
        gateway: task,
        _discovery: discovery,
        directory,
    })))
}

pub(crate) async fn discover() -> io::Result<Vec<room::DiscoveredRoom>> {
    Discovery::new()?.named_rooms(Duration::from_secs(2)).await
}

pub(crate) async fn resolve(code: Invite, relays: Vec<String>) -> Option<Route> {
    let lan = discover().await.ok().and_then(|rooms| {
        rooms
            .into_iter()
            .map(|room| room.route)
            .find(|route| code.matches_node(route.node))
    });
    if lan.is_some() || relays.is_empty() {
        return lan;
    }
    kr_p2p::directory::resolve(&code, &relays).await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    const TEST_ROOT: &str = "KR_PLAYER_TEST_FRIENDS_CHILD_ROOT";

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

    #[test]
    fn service_drop_releases_same_loopback_port_and_locks_ten_times() {
        let root = std::env::temp_dir().join(format!(
            "kr-player-friends-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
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
                assert!(open_lock(&root.join(name)).try_lock().is_ok(), "{name}");
            }
            fs::remove_file(root.join("owner.cancel")).unwrap();
            fs::remove_file(&ready).unwrap();
        }
        fs::remove_dir_all(root).unwrap();
    }
}
