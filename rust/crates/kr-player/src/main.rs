#![deny(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod account;
mod desktop;
mod diag;
mod friends;
mod game;
mod guide;
#[cfg(any(windows, test))]
mod ime_guard;
mod look;
mod servers;
mod strings;
#[cfg_attr(windows, allow(unsafe_code))]
mod tray;
mod ui;
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_game;

use game::{Config, LaunchOptions, Session, StartError};
use iced::{Event, Subscription, Task, Theme, event, keyboard, widget::image, window};
use kr_tunnel::launch_tls;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs,
    net::TcpStream,
    path::Path,
    time::{Duration, Instant},
};
use strings::{Copy, Language};
use zeroize::Zeroizing;

#[derive(Clone, Copy, Default, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Mode {
    #[default]
    #[serde(alias = "online")]
    Servers,
    OfflineFriends,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Settings,
    Help(guide::Section),
    Register,
    Change,
    Delete,
    Recover,
    WebShop,
    AccountResult,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Server {
    Checking,
    Ready(u32),
    Offline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Files {
    Checking,
    Ready,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlayState {
    Inactive,
    Checking,
    Starting,
    Running,
    Error,
    WaitingForServer,
    Ready,
}

fn should_auto_repair(requested_repair: bool, attempted: bool, success: bool) -> bool {
    !requested_repair && !attempted && !success
}

fn should_minimize_for_game(auto_minimize: bool, closing: bool) -> bool {
    auto_minimize && !closing
}

fn should_restore_after_game(auto_minimized: bool, closing: bool) -> bool {
    auto_minimized && !closing
}

fn should_warn_on_focus_return(focused: bool, session_active: bool, focus_was_lost: bool) -> bool {
    focused && session_active && focus_was_lost
}

#[derive(Clone)]
enum Message {
    Language(Language),
    DisplayMode(game::DisplayMode),
    DisplayCompat(bool),
    ImeGuard(bool),
    AutoMinimize(bool),
    Mode(Mode),
    Select(servers::Id),
    Open(Screen),
    Dismiss,
    Tab(bool),
    Login(String),
    DisplayName(String),
    Password(Zeroizing<String>),
    Current(Zeroizing<String>),
    Code(Zeroizing<String>),
    Submit,
    TogglePassword,
    SaveCode,
    SavedCode(Result<bool, ()>),
    AccountDone(Result<Option<Zeroizing<String>>, ()>),
    WebShopDone(Result<(), ()>),
    CopyCode,
    Tick,
    AnimationTick,
    AnimationStyle(look::AnimationStyle),
    MinimizedState(Option<bool>),
    Resize(iced::Size),
    FitWindow(window::Id, iced::Size),
    Status(servers::Id, Server),
    CheckFiles(bool),
    Retry,
    RepairFromHome,
    Prepared(Result<bool, ()>, bool),
    Play,
    FriendsName(String),
    FriendsCode(String),
    ServerInvite(String),
    AddServer,
    RemoveServer(servers::Id),
    ServerConnected(
        u64,
        servers::Id,
        bool,
        Result<(std::sync::Arc<servers::Bridge>, Server), ()>,
    ),
    FriendsHost,
    FriendsBotMode(friends::BotMode),
    FriendsInitialBots(friends::InitialBots),
    FriendsBotDifficulty(friends::BotDifficulty),
    FriendsHosted(Result<friends::Host, ()>),
    FriendsJoin,
    FriendsFind,
    FriendsFound(Vec<kr_p2p::room::DiscoveredRoom>),
    FriendsSelect(kr_p2p::room::Route),
    FriendsCopy,
    FriendsCopyDirect,
    ToggleRevealInvite,
    PasteInvite,
    ClipboardInvite(Option<String>),
    FriendsLaunch(Result<Session, StartError>),
    Started(Result<Session, StartError>),
    Desktop(desktop::Action),
    DesktopDone(desktop::Action, bool),
    Stop,
    Close,
    WindowFocus(bool),
}

#[derive(Default)]
struct Form {
    login: String,
    display_name: String,
    password: Zeroizing<String>,
    current: Zeroizing<String>,
    code: Zeroizing<String>,
    edited: bool,
    reveal: bool,
}

impl Form {
    fn error(&self, screen: Screen) -> Option<Copy> {
        let login = self.login.trim();
        let password = |value: &str| {
            (12..=128).contains(&value.len())
                && value.bytes().all(|b| b == b' ' || b.is_ascii_graphic())
        };
        if !(3..=32).contains(&login.len())
            || !login
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Some(Copy::LoginHint);
        }
        if screen == Screen::Register && self.display_name.trim().is_empty() {
            return Some(Copy::NameHint);
        }
        if matches!(screen, Screen::Change | Screen::Delete) && !password(&self.current) {
            return Some(Copy::PasswordHint);
        }
        if screen == Screen::Recover {
            let code = self.code.trim();
            if code.len() != 64 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Some(Copy::CodeHint);
            }
        }
        if screen != Screen::Delete && !password(&self.password) {
            return Some(Copy::PasswordHint);
        }
        None
    }
}

struct Player {
    config: Option<Config>,
    launch_options: LaunchOptions,
    auto_minimize: bool,
    auto_minimized: bool,
    minimize_at: Option<Instant>,
    window_id: Option<window::Id>,
    tray: Option<tray::TrayHandle>,
    hidden_to_tray: bool,
    restore_grace_until: Option<Instant>,
    pending_focus_ticks: u8,
    friends_name: String,
    friends_code: String,
    friends_bots: friends::BotOptions,
    server_invite: String,
    server_notice: Option<Copy>,
    server_connecting: bool,
    server_generation: u64,
    server_bridge: Option<std::sync::Arc<servers::Bridge>>,
    #[cfg(windows)]
    firewall_busy: bool,
    friends_host: Option<friends::Host>,
    friends_list: Vec<kr_p2p::room::DiscoveredRoom>,
    friends_finding: bool,
    friends_notice: Option<Copy>,
    reveal_room_code: bool,
    pending_invite: Option<kr_p2p::ParsedInvite>,
    art: Option<image::Handle>,
    animated: Option<AnimationAssets>,
    animation_phase: f32,
    animation_style: look::AnimationStyle,
    language: Language,
    mode: Mode,
    screen: Option<Screen>,
    form: Form,
    submitting: bool,
    recovery: Option<Zeroizing<String>>,
    catalog: Vec<servers::Entry>,
    server_prefs: servers::Preferences,
    server: Server,
    probing: bool,
    files: Files,
    starting: bool,
    session: Option<Session>,
    closing: bool,
    launch_error: Option<Copy>,
    focus_notice: Option<Copy>,
    game_focus_lost: bool,
    preference_error: bool,
    initial_repair_attempted: bool,
    modal_notice: Option<(Copy, bool)>,
    tick: usize,
    size: iced::Size,
    paint: u8,
}

#[derive(Clone)]
struct AnimationAssets {
    background: image::Handle,
    hair: image::Handle,
    orb: image::Handle,
}

fn play_state(
    mode: Mode,
    files: Files,
    server: Server,
    starting: bool,
    running: bool,
    failure: bool,
) -> PlayState {
    if mode == Mode::OfflineFriends {
        PlayState::Inactive
    } else if running {
        PlayState::Running
    } else if starting {
        PlayState::Starting
    } else if files == Files::Checking {
        PlayState::Checking
    } else if files == Files::Error || failure {
        PlayState::Error
    } else if matches!(server, Server::Ready(_)) {
        PlayState::Ready
    } else {
        PlayState::WaitingForServer
    }
}

fn preference<T: Default + DeserializeOwned>(state: Option<&Path>, file: &str) -> T {
    read_preference(state, file).unwrap_or_default()
}

fn read_preference<T: DeserializeOwned>(state: Option<&Path>, file: &str) -> Option<T> {
    state
        .and_then(|p| fs::read(p.join(file)).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

fn save_preference(state: Option<&Path>, file: &str, value: impl Serialize) -> bool {
    state.is_none_or(|p| {
        serde_json::to_vec(&value).is_ok_and(|bytes| fs::write(p.join(file), bytes).is_ok())
    })
}

fn default_friends_name(name: &mut String) {
    if name.trim().is_empty() {
        *name = "Player1".to_owned();
    }
}

const ACCOUNT_LOGIN: &str = "account-login";
const DISPLAY_COMPAT_FILE: &str = "display_compat.json";
const DISPLAY_MODE_FILE: &str = "display_mode.json";
const WINDOW_SIZE_SAVE_FILE: &str = "window_size.txt";
const IME_GUARD_FILE: &str = "ime_guard.json";
const AUTO_MINIMIZE_FILE: &str = "auto_minimize.json";
const ANIMATION_STYLE_FILE: &str = "animation_style.json";
const FRIENDS_BOTS_FILE: &str = "friends-bots.json";
// 16:9, the aspect of the launcher key art (local/assets/launcher/launch.png).
const WINDOW_SIZE: iced::Size = iced::Size::new(1456.0, 819.0);
const MINIMUM: iced::Size = iced::Size::new(1067.0, 600.0);

fn fitted_window(monitor: iced::Size) -> iced::Size {
    let scale = (monitor.width / WINDOW_SIZE.width)
        .min((monitor.height - 106.0) / WINDOW_SIZE.height)
        .clamp(0.4, 1.0);
    iced::Size::new(
        (WINDOW_SIZE.width * scale).round(),
        (WINDOW_SIZE.height * scale).round(),
    )
}

fn fit_monitor() -> Task<Message> {
    // Query the monitor from an unmapped window, then create the visible
    // window at the final size. This avoids a stale first X11 surface.
    let (_, opened) = window::open(window::Settings {
        size: iced::Size::new(1.0, 1.0),
        position: window::Position::Centered,
        visible: false,
        platform_specific: window_platform_settings(),
        ..Default::default()
    });
    opened.then(|id| {
        window::monitor_size(id)
            .map(move |monitor| Message::FitWindow(id, monitor.map_or(WINDOW_SIZE, fitted_window)))
    })
}

#[cfg(windows)]
fn window_platform_settings() -> iced::window::settings::PlatformSpecific {
    // Wine may expose no OLE drop target and Winit 0.30 asserts on the
    // resulting E_NOINTERFACE. The launcher has no drag-and-drop flow.
    iced::window::settings::PlatformSpecific {
        drag_and_drop: false,
        ..Default::default()
    }
}

#[cfg(not(windows))]
fn window_platform_settings() -> iced::window::settings::PlatformSpecific {
    iced::window::settings::PlatformSpecific::default()
}

fn probe(config: &Config) -> Server {
    let start = Instant::now();
    let result = (|| -> std::io::Result<bool> {
        let timeout = Duration::from_secs(2);
        let route = config
            .route()
            .ok_or_else(|| std::io::Error::other("online server not configured"))?;
        let socket = TcpStream::connect_timeout(&route.account.into(), timeout)?;
        let mut stream = launch_tls::connect(socket, fs::read(route.account_cert)?, timeout)?;
        launch_tls::write_frame(
            &mut stream,
            b"{\"op\":\"status\"}\n",
            launch_tls::REQUEST_LIMIT,
        )?;
        let reply: serde_json::Value =
            serde_json::from_slice(&launch_tls::read_frame(&mut stream, 256)?)
                .map_err(std::io::Error::other)?;
        Ok(reply["ok"] == true && reply["ready"] == true)
    })();
    if matches!(result, Ok(true)) {
        Server::Ready(u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX))
    } else {
        Server::Offline
    }
}

impl Player {
    fn boot() -> (Self, Task<Message>) {
        let preview = std::env::args_os()
            .nth(1)
            .is_some_and(|arg| arg == "--preview");
        let config = if preview { None } else { Config::load().ok() };
        if let Some(c) = &config {
            let pkg = c.package_prefix().unwrap_or("unknown");
            diag::record(
                &c.state,
                "boot",
                &format!(
                    "v={} pkg={pkg} os={}/{}",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ),
            );
        }
        let cli_invite = std::env::args()
            .skip(1)
            .filter(|arg| arg != "--preview")
            .find_map(|arg| kr_p2p::extract_invite(&arg));
        let state = config.as_ref().map(|c| c.state.as_path());
        let language: Language = preference(state, "language.json");
        let mut mode = preference(state, "mode.json");
        if let Some(inv) = &cli_invite {
            mode = if inv.is_server() {
                Mode::Servers
            } else {
                Mode::OfflineFriends
            };
        }
        let mut friends_name: String = preference(state, "friends-name.json");
        default_friends_name(&mut friends_name);
        let friends_bots: friends::BotOptions = preference(state, FRIENDS_BOTS_FILE);
        let defaults = LaunchOptions::default();
        let launch_options = LaunchOptions {
            display_compat: read_preference(state, DISPLAY_COMPAT_FILE)
                .unwrap_or(defaults.display_compat),
            ime_guard: read_preference(state, IME_GUARD_FILE).unwrap_or(defaults.ime_guard),
            display_mode: read_preference(state, DISPLAY_MODE_FILE)
                .unwrap_or(defaults.display_mode),
        };
        let auto_minimize = read_preference(state, AUTO_MINIMIZE_FILE).unwrap_or(true);
        let mut catalog: Vec<_> = config
            .as_ref()
            .and_then(|cfg| servers::Entry::bundled(cfg).ok())
            .into_iter()
            .collect();
        let mut server_prefs: servers::Preferences = preference(state, "servers.json");
        catalog.extend(server_prefs.entries());
        if !catalog
            .iter()
            .any(|entry| Some(&entry.id) == server_prefs.selected.as_ref())
        {
            server_prefs.selected = catalog.first().map(|entry| entry.id.clone());
        }
        let art = look::decode_art(config.as_ref().and_then(|c| {
            kr_player::launcher_art(&c.bundle, &c.manifest_sha256)
                .ok()
                .flatten()
        }));
        let animated = config
            .as_ref()
            .and_then(|c| {
                kr_player::launcher_layers(&c.bundle, &c.manifest_sha256)
                    .ok()
                    .flatten()
            })
            .and_then(|layers| {
                Some(AnimationAssets {
                    background: look::decode_layer(layers.background)?,
                    hair: look::decode_layer(layers.hair)?,
                    orb: look::decode_layer(layers.orb)?,
                })
            });
        let animation_style = std::env::var("LANBOOM_ANIMATION_STYLE")
            .ok()
            .or_else(|| state.and_then(|p| read_preference(Some(p), ANIMATION_STYLE_FILE)))
            .map_or(look::AnimationStyle::Calm, |id: String| {
                look::AnimationStyle::from_id(&id)
            });
        let tray = tray::TrayHandle::spawn(
            look::icon_rgba(),
            tray::TrayLabels {
                title: language.get(Copy::Title).to_owned(),
                open: language.get(Copy::TrayOpen).to_owned(),
                quit: language.get(Copy::TrayQuit).to_owned(),
            },
        );
        let mut player = Self {
            config,
            launch_options,
            auto_minimize,
            auto_minimized: false,
            minimize_at: None,
            window_id: None,
            tray,
            hidden_to_tray: false,
            restore_grace_until: None,
            pending_focus_ticks: 0,
            friends_name,
            friends_code: String::new(),
            friends_bots,
            server_invite: String::new(),
            server_notice: None,
            server_connecting: false,
            server_generation: 0,
            server_bridge: None,
            #[cfg(windows)]
            firewall_busy: false,
            friends_host: None,
            friends_list: Vec::new(),
            friends_finding: false,
            friends_notice: None,
            reveal_room_code: false,
            pending_invite: cli_invite,
            art,
            animated,
            animation_phase: 0.0,
            animation_style,
            language,
            mode,
            screen: None,
            form: Form::default(),
            submitting: false,
            recovery: None,
            catalog,
            server_prefs,
            server: Server::Checking,
            probing: false,
            files: Files::Error,
            starting: false,
            session: None,
            closing: false,
            launch_error: None,
            focus_notice: None,
            game_focus_lost: false,
            preference_error: false,
            initial_repair_attempted: false,
            modal_notice: None,
            tick: 0,
            size: WINDOW_SIZE,
            paint: 0,
        };
        let check = player.check_files(false);
        let status = player.check_server();
        let discovery = if player.mode == Mode::OfflineFriends && player.config.is_some() {
            player.update(Message::FriendsFind)
        } else {
            Task::none()
        };
        (
            player,
            Task::batch([check, status, discovery, fit_monitor()]),
        )
    }

    fn play_state(&self) -> PlayState {
        play_state(
            self.mode,
            self.files,
            self.server,
            self.starting,
            self.session.is_some(),
            self.launch_error.is_some(),
        )
    }

    fn selected(&self) -> Option<&servers::Entry> {
        let selected = self.server_prefs.selected.as_ref()?;
        self.catalog.iter().find(|entry| &entry.id == selected)
    }

    fn selected_config(&self) -> Option<Config> {
        let selected = self.selected()?;
        let route = selected
            .route
            .as_ref()
            .or_else(|| self.server_bridge.as_ref().map(|bridge| &bridge.route))?;
        Some(self.config.clone()?.with_route(route))
    }

    fn save_servers(&mut self) {
        self.preference_error = !save_preference(
            self.config.as_ref().map(|c| c.state.as_path()),
            "servers.json",
            &self.server_prefs,
        );
    }

    fn connect_server(
        &mut self,
        invite: kr_p2p::Invite,
        hint: Option<std::net::SocketAddr>,
        add: bool,
    ) -> Task<Message> {
        let Some(config) = self.config.clone() else {
            return Task::none();
        };
        self.server_connecting = true;
        self.server_generation = self.server_generation.wrapping_add(1);
        let generation = self.server_generation;
        let id = invite.to_string();
        let state = config.state.clone();
        Task::perform(
            async move {
                let bridge = servers::Bridge::open_with_hint(&config.state, &invite, hint)
                    .await
                    .inspect_err(|err| diag::record(&state, "s1_connect_error", &err.to_string()))
                    .map_err(|_| ())?;
                let config = config.with_route(&bridge.route);
                let status = tokio::task::spawn_blocking(move || probe(&config))
                    .await
                    .unwrap_or(Server::Offline);
                Ok((bridge, status))
            },
            move |result| Message::ServerConnected(generation, id.clone(), add, result),
        )
    }

    fn resolve_and_connect_short_server(&mut self, input: String) -> Task<Message> {
        let Some(config) = self.config.clone() else {
            return Task::none();
        };
        self.server_connecting = true;
        self.server_generation = self.server_generation.wrapping_add(1);
        let generation = self.server_generation;
        let relays = config.friends_directory.clone();
        let state = config.state.clone();
        Task::perform(
            async move {
                let route = kr_p2p::directory::resolve_server_route(&input, &relays)
                    .await
                    .inspect_err(|err| diag::record(&state, "sv_resolve_error", &err.to_string()))
                    .map_err(|_| String::new())?;
                let id = route.invite.to_string();
                let bridge = servers::Bridge::open_with_route(
                    &config.state,
                    &route.invite,
                    route.hints,
                    route.relay,
                )
                .await
                .inspect_err(|err| diag::record(&state, "s1_connect_error", &err.to_string()))
                .map_err(|_| id.clone())?;
                let config = config.with_route(&bridge.route);
                let status = tokio::task::spawn_blocking(move || probe(&config))
                    .await
                    .unwrap_or(Server::Offline);
                Ok((id, bridge, status))
            },
            move |res| match res {
                Ok((id, bridge, status)) => {
                    Message::ServerConnected(generation, id, true, Ok((bridge, status)))
                }
                Err(id) => Message::ServerConnected(generation, id, true, Err(())),
            },
        )
    }

    fn dispatch_parsed_invite(&mut self, parsed: kr_p2p::ParsedInvite) -> Task<Message> {
        let canonical = parsed.canonical_text();
        if parsed.is_server() {
            self.mode = Mode::Servers;
            let _ = save_preference(
                self.config.as_ref().map(|c| c.state.as_path()),
                "mode.json",
                self.mode,
            );
            self.server_invite = canonical;
            self.server_notice = None;
            return self.update(Message::AddServer);
        }
        self.mode = Mode::OfflineFriends;
        let _ = save_preference(
            self.config.as_ref().map(|c| c.state.as_path()),
            "mode.json",
            self.mode,
        );
        default_friends_name(&mut self.friends_name);
        self.friends_code = canonical;
        self.friends_notice = None;
        if self.files == Files::Ready {
            return self.update(Message::FriendsJoin);
        }
        Task::none()
    }

    fn select_server(&mut self, id: Option<servers::Id>) {
        self.server_prefs.selected = id;
        self.server_bridge = None;
        self.server_generation = self.server_generation.wrapping_add(1);
        self.server_connecting = false;
        self.probing = false;
        self.server = Server::Checking;
        self.launch_error = None;
        self.save_servers();
    }

    fn server_editable(&self) -> bool {
        self.mode == Mode::Servers
            && self.config.is_some()
            && self.screen.is_none()
            && !self.starting
            && self.session.is_none()
            && !self.closing
            && !self.server_connecting
    }

    fn check_server(&mut self) -> Task<Message> {
        if self.server_connecting || self.closing {
            return Task::none();
        }
        if self.mode == Mode::Servers
            && self.server_bridge.is_none()
            && self.session.is_none()
            && !self.starting
            && let Some(invite) = self.selected().and_then(|entry| entry.invite.clone())
        {
            if matches!(self.server, Server::Ready(_)) {
                self.server = Server::Checking;
            }
            return self.connect_server(invite, None, false);
        }
        if !self.probing
            && let Some((c, id)) = self
                .selected_config()
                .zip(self.server_prefs.selected.clone())
        {
            self.probing = true;
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || probe(&c))
                        .await
                        .unwrap_or(Server::Offline)
                },
                move |status| Message::Status(id.clone(), status),
            );
        }
        if self.selected().is_none() {
            self.server = Server::Offline;
        }
        Task::none()
    }

    fn check_files(&mut self, repair: bool) -> Task<Message> {
        if self.files == Files::Checking || self.starting || self.session.is_some() {
            return Task::none();
        }
        let Some(c) = self.config.clone() else {
            return Task::none();
        };
        self.files = Files::Checking;
        self.launch_error = None;
        self.modal_notice = None;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    kr_player::maintain_install(
                        &c.bundle,
                        &c.manifest_sha256,
                        &c.installation,
                        repair,
                    )
                    .inspect(|repaired| {
                        diag::record(
                            &c.state,
                            "files_ok",
                            &format!("repair={repair} repaired={repaired}"),
                        );
                    })
                    .map_err(|err| {
                        diag::record(&c.state, "files_error", &format!("repair={repair} {err}"));
                    })
                })
                .await
                .unwrap_or(Err(()))
            },
            move |result| Message::Prepared(result, repair),
        )
    }

    fn show(&mut self, screen: Option<Screen>) {
        self.screen = screen;
        self.form = Form::default();
        if matches!(
            screen,
            Some(
                Screen::Register
                    | Screen::Change
                    | Screen::Delete
                    | Screen::Recover
                    | Screen::WebShop
            )
        ) && let Some(id) = &self.server_prefs.selected
            && let Some(login) = self.server_prefs.login(id)
        {
            self.form.login = login.to_owned();
        }
        self.recovery = None;
        self.modal_notice = None;
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        // TinySkia needs a full-surface invalidation for state changes,
        // but bumping on idle 250ms ticks causes visible flicker while hovering modals.
        if !matches!(message, Message::Tick | Message::MinimizedState(_)) {
            self.paint = self.paint.wrapping_add(1);
        }
        match message {
            Message::FitWindow(probe, size) => {
                self.size = size;
                let (id, opened) = window::open(window::Settings {
                    size,
                    min_size: Some(iced::Size::new(
                        MINIMUM.width.min(size.width),
                        MINIMUM.height.min(size.height),
                    )),
                    position: window::Position::Centered,
                    exit_on_close_request: false,
                    icon: look::window_icon(),
                    platform_specific: window_platform_settings(),
                    ..Default::default()
                });
                self.window_id = Some(id);
                return opened.then(move |_| window::close(probe));
            }
            Message::Resize(size) => self.size = size,
            Message::Language(language) => {
                self.language = language;
                self.preference_error = !save_preference(
                    self.config.as_ref().map(|c| c.state.as_path()),
                    "language.json",
                    language,
                );
            }
            Message::DisplayMode(display_mode) => {
                self.launch_options.display_mode = display_mode;
                if let Some(cfg) = &self.config {
                    let _ = fs::remove_file(cfg.state.join(WINDOW_SIZE_SAVE_FILE));
                }
                self.preference_error = !save_preference(
                    self.config.as_ref().map(|c| c.state.as_path()),
                    DISPLAY_MODE_FILE,
                    display_mode,
                );
            }
            Message::DisplayCompat(enabled) => {
                self.launch_options.display_compat = enabled;
                self.preference_error = !save_preference(
                    self.config.as_ref().map(|c| c.state.as_path()),
                    DISPLAY_COMPAT_FILE,
                    enabled,
                );
            }
            Message::ImeGuard(enabled) => {
                self.launch_options.ime_guard = enabled;
                self.preference_error = !save_preference(
                    self.config.as_ref().map(|c| c.state.as_path()),
                    IME_GUARD_FILE,
                    enabled,
                );
            }
            Message::AutoMinimize(enabled) => {
                self.auto_minimize = enabled;
                self.preference_error = !save_preference(
                    self.config.as_ref().map(|c| c.state.as_path()),
                    AUTO_MINIMIZE_FILE,
                    enabled,
                );
            }
            Message::Mode(mode)
                if self.screen.is_none()
                    && !self.starting
                    && self.session.is_none()
                    && !self.server_connecting =>
            {
                self.mode = mode;
                self.preference_error = !save_preference(
                    self.config.as_ref().map(|c| c.state.as_path()),
                    "mode.json",
                    mode,
                );
                if mode == Mode::OfflineFriends {
                    default_friends_name(&mut self.friends_name);
                    if self.config.is_some() {
                        return self.update(Message::FriendsFind);
                    }
                }
                return self.check_server();
            }
            Message::Select(id)
                if self.server_editable() && self.catalog.iter().any(|entry| entry.id == id) =>
            {
                if self.server_prefs.selected.as_ref() != Some(&id) {
                    self.server_notice = None;
                    self.select_server(Some(id));
                    return self.check_server();
                }
            }
            Message::AddServer if self.server_editable() => {
                let Some(parsed) = kr_p2p::extract_invite(&self.server_invite) else {
                    self.server_notice = Some(Copy::InviteBad);
                    return Task::none();
                };
                if !parsed.is_server() {
                    return self.dispatch_parsed_invite(parsed);
                }
                match parsed {
                    kr_p2p::ParsedInvite::ServerFull(invite) => {
                        let id = invite.to_string();
                        if !self.catalog.iter().any(|entry| entry.id == id)
                            && !self.server_prefs.has_space()
                        {
                            self.server_notice = Some(Copy::ServerListFull);
                            return Task::none();
                        }
                        self.server_notice = None;
                        return self.connect_server(invite, None, true);
                    }
                    kr_p2p::ParsedInvite::ServerShort(sv) => {
                        if !self.server_prefs.has_space() {
                            self.server_notice = Some(Copy::ServerListFull);
                            return Task::none();
                        }
                        self.server_notice = None;
                        return self.resolve_and_connect_short_server(sv.to_string());
                    }
                    _ => unreachable!(),
                }
            }
            Message::RemoveServer(id) if self.server_editable() => {
                if self
                    .catalog
                    .iter()
                    .any(|entry| entry.id == id && entry.invite.is_some())
                {
                    self.catalog.retain(|entry| entry.id != id);
                    self.server_prefs.remove(&id);
                    self.server_notice = None;
                    if self.server_prefs.selected.as_ref() == Some(&id) {
                        self.select_server(self.catalog.first().map(|entry| entry.id.clone()));
                        return self.check_server();
                    }
                    self.save_servers();
                }
            }
            Message::ServerConnected(generation, id, add, result)
                if generation == self.server_generation =>
            {
                self.server_connecting = false;
                if let Ok((bridge, status)) = result {
                    if add {
                        let name = bridge.name().to_owned();
                        self.server_prefs.add(id.clone(), name.clone());
                        if let Some(entry) = self.catalog.iter_mut().find(|entry| entry.id == id) {
                            entry.name = Some(name);
                        } else if let Some(entry) = servers::Entry::invited(&id, name) {
                            self.catalog.push(entry);
                        }
                        self.select_server(Some(id));
                        self.server_invite.clear();
                    }
                    self.server = status;
                    self.server_bridge = Some(bridge);
                } else if add {
                    self.server_notice = Some(Copy::InviteUnavailable);
                } else {
                    self.server = Server::Offline;
                }
            }
            Message::Open(screen) if !self.submitting => {
                if self.server_connecting
                    && matches!(
                        screen,
                        Screen::Register
                            | Screen::Recover
                            | Screen::Change
                            | Screen::Delete
                            | Screen::WebShop
                    )
                {
                    return Task::none();
                }
                self.show(Some(screen));
                if let Screen::Help(section) = screen {
                    return iced::widget::operation::snap_to(
                        section.scroll_id(),
                        iced::widget::scrollable::RelativeOffset::START,
                    );
                }
                if matches!(
                    screen,
                    Screen::Register
                        | Screen::Change
                        | Screen::Delete
                        | Screen::Recover
                        | Screen::WebShop
                ) {
                    return iced::widget::operation::focus(ACCOUNT_LOGIN);
                }
            }
            Message::Tab(back) if !self.submitting => {
                return if back {
                    iced::widget::operation::focus_previous()
                } else {
                    iced::widget::operation::focus_next()
                };
            }
            Message::Dismiss if !self.submitting => self.show(None),
            Message::Login(login) => {
                self.form.login = login;
                self.form.edited = true;
                self.modal_notice = None;
            }
            Message::DisplayName(name) => {
                self.form.display_name = name;
                self.form.edited = true;
                self.modal_notice = None;
            }
            Message::Password(password) => {
                self.form.password = password;
                self.form.edited = true;
                self.modal_notice = None;
            }
            Message::Current(current) => {
                self.form.current = current;
                self.form.edited = true;
                self.modal_notice = None;
            }
            Message::Code(code) => {
                self.form.code = code;
                self.form.edited = true;
                self.modal_notice = None;
            }
            Message::TogglePassword if !self.submitting => self.form.reveal = !self.form.reveal,
            Message::Submit if !self.submitting => {
                self.form.edited = true;
                if let (Some(c), Some(screen)) = (self.selected_config(), self.screen)
                    && matches!(self.server, Server::Ready(_))
                    && self.form.error(screen).is_none()
                {
                    if screen == Screen::WebShop {
                        self.submitting = true;
                        self.modal_notice = None;
                        let login = self.form.login.clone();
                        let password = self.form.password.clone();
                        return Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    account::open_web_shop_with_login(&c, &login, &password)
                                })
                                .await
                                .unwrap_or(Err(()))
                            },
                            Message::WebShopDone,
                        );
                    }
                    if matches!(
                        screen,
                        Screen::Register | Screen::Change | Screen::Delete | Screen::Recover
                    ) {
                        self.submitting = true;
                        self.modal_notice = None;
                        let form = std::mem::take(&mut self.form);
                        self.form.login.clone_from(&form.login);
                        self.form.display_name.clone_from(&form.display_name);
                        return Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    account::account(&c, screen, form)
                                })
                                .await
                                .unwrap_or(Err(()))
                            },
                            Message::AccountDone,
                        );
                    }
                }
            }
            Message::WebShopDone(result) => {
                self.submitting = false;
                match result {
                    Ok(()) => {
                        if let Some(id) = self.server_prefs.selected.clone() {
                            self.server_prefs
                                .remember(id, self.form.login.trim(), false);
                            self.save_servers();
                        }
                        self.form.password = Zeroizing::new(String::new());
                        self.modal_notice = Some((Copy::WebShopOpened, false));
                    }
                    Err(()) => self.modal_notice = Some((Copy::AccountBad, true)),
                }
            }
            Message::AccountDone(result) => {
                self.submitting = false;
                match result {
                    Ok(code) => {
                        if let Some(id) = self.server_prefs.selected.clone() {
                            self.server_prefs.remember(
                                id,
                                self.form.login.trim(),
                                self.screen == Some(Screen::Delete),
                            );
                            self.save_servers();
                        }
                        self.screen = Some(Screen::AccountResult);
                        self.form = Form::default();
                        self.recovery = code;
                        self.modal_notice = Some((Copy::AccountOk, false));
                    }
                    Err(()) => self.modal_notice = Some((Copy::AccountBad, true)),
                }
            }
            Message::CopyCode => {
                if let Some(code) = &self.recovery {
                    self.modal_notice = Some((Copy::Copied, false));
                    return iced::clipboard::write(code.to_string());
                }
            }
            Message::SaveCode => {
                if let Some(code) = self.recovery.clone() {
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                desktop::save_recovery(&code).map_err(|_| ())
                            })
                            .await
                            .unwrap_or(Err(()))
                        },
                        Message::SavedCode,
                    );
                }
            }
            Message::SavedCode(result) if self.screen == Some(Screen::AccountResult) => {
                match result {
                    Ok(true) => self.modal_notice = Some((Copy::CodeSaved, false)),
                    Err(()) => self.modal_notice = Some((Copy::CodeSaveBad, true)),
                    Ok(false) => {}
                }
            }
            Message::CheckFiles(repair) => return self.check_files(repair),
            Message::RepairFromHome if self.screen.is_none() => {
                self.show(Some(Screen::Settings));
                return self.check_files(true);
            }
            Message::Retry
                if self.screen.is_none() && self.play_state() == PlayState::WaitingForServer =>
            {
                if self.server == Server::Offline && !self.server_connecting {
                    self.server_bridge = None;
                    self.server = Server::Checking;
                    return self.check_server();
                }
            }
            Message::Retry if self.screen.is_none() && self.play_state() == PlayState::Error => {
                if self.files == Files::Error || matches!(self.launch_error, Some(Copy::FilesBad)) {
                    return self.check_files(false);
                }
                // Refresh right in place on the launcher UI instead of aggressively launching/hiding.
                self.launch_error = None;
                self.minimize_at = None;
                self.paint = self.paint.wrapping_add(1);
                if self.mode == Mode::Servers {
                    if self.server == Server::Offline
                        || self
                            .server_bridge
                            .as_ref()
                            .is_some_and(|bridge| !bridge.is_alive())
                        || (self.server_bridge.is_none()
                            && self.selected().is_some_and(|entry| entry.invite.is_some()))
                    {
                        self.server_bridge = None;
                        self.server = Server::Checking;
                    }
                    return self.check_server();
                }
            }
            Message::Prepared(result, requested_repair) => {
                if should_auto_repair(
                    requested_repair,
                    self.initial_repair_attempted,
                    result.is_ok(),
                ) {
                    self.files = Files::Error;
                    self.initial_repair_attempted = true;
                    return self.check_files(true);
                }
                self.files = if result.is_ok() {
                    Files::Ready
                } else {
                    Files::Error
                };
                if result.is_ok() {
                    self.initial_repair_attempted = false;
                }
                if requested_repair {
                    self.modal_notice = Some(match result {
                        Ok(true) => (Copy::FilesRepaired, false),
                        Ok(false) => (Copy::FilesOk, false),
                        Err(()) => (Copy::FilesBad, true),
                    });
                }
                if self.files == Files::Ready
                    && let Some(pending) = self.pending_invite.take()
                {
                    return self.dispatch_parsed_invite(pending);
                }
            }
            Message::Status(id, status) if self.server_prefs.selected.as_ref() == Some(&id) => {
                self.server = status;
                self.probing = false;
                if status == Server::Offline
                    && self.session.is_none()
                    && !self.starting
                    && self.server_bridge.is_some()
                {
                    // Drop dead S1 tunnel bridge so the next periodic check or Play redials cleanly.
                    self.server_bridge = None;
                }
            }
            Message::Play
                if self.screen.is_none()
                    && !self.server_connecting
                    && !self.closing
                    && self.play_state() == PlayState::Ready =>
            {
                if self
                    .server_bridge
                    .as_ref()
                    .is_some_and(|bridge| !bridge.is_alive())
                {
                    self.server_bridge = None;
                    self.server = Server::Checking;
                    return self.check_server();
                }
                if let Some(c) = self.selected_config() {
                    self.starting = true;
                    let c = c.with_launch_options(self.launch_options);
                    let language = self.language;
                    let bridge = self.server_bridge.clone();
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                let _bridge = bridge;
                                game::start(c, language)
                            })
                            .await
                            .unwrap_or(Err(StartError::Launch))
                        },
                        Message::Started,
                    );
                } else {
                    self.server = Server::Checking;
                    return self.check_server();
                }
            }
            Message::Started(result) => {
                self.starting = false;
                match result {
                    Ok(session) => {
                        self.session = Some(session);
                        self.focus_notice = None;
                        self.game_focus_lost = false;
                        if self.closing {
                            self.stop_game();
                        } else {
                            return self.minimize_for_game();
                        }
                    }
                    Err(error) => {
                        self.focus_notice = None;
                        self.game_focus_lost = false;
                        self.launch_error = Some(match error {
                            StartError::Integrity => Copy::FilesBad,
                            StartError::WritableFiles => Copy::WriteBad,
                            StartError::Launch => Copy::StartBad,
                            StartError::Version => Copy::FriendsVersion,
                        })
                    }
                }
            }
            Message::FriendsName(name) if name.len() <= 96 => self.friends_name = name,
            Message::FriendsBotMode(mode) if self.friends_editable() => {
                self.friends_bots.mode = mode;
                self.save_friends_bots();
            }
            Message::FriendsInitialBots(count) if self.friends_editable() => {
                self.friends_bots.initial_bots = count;
                self.save_friends_bots();
            }
            Message::FriendsBotDifficulty(difficulty) if self.friends_editable() => {
                self.friends_bots.difficulty = difficulty;
                self.save_friends_bots();
            }
            Message::FriendsCode(code) if code.len() <= 512 => {
                self.friends_notice = None;
                let up = code.trim_start();
                if up.starts_with("S1-")
                    || up
                        .get(..3)
                        .is_some_and(|head| head.eq_ignore_ascii_case("sv-"))
                {
                    self.server_invite = code.trim().to_owned();
                    return self.update(Message::Mode(Mode::Servers));
                }
                self.friends_code = code;
            }
            Message::ServerInvite(code) if code.len() <= 512 => {
                let input = code.trim();
                if input.starts_with("O1-")
                    || input.starts_with("O1D-")
                    || input
                        .get(..3)
                        .is_some_and(|head| head.eq_ignore_ascii_case("pr-"))
                    || input
                        .get(..4)
                        .is_some_and(|head| head.eq_ignore_ascii_case("lan-"))
                {
                    self.friends_code = input.to_owned();
                    return self.update(Message::Mode(Mode::OfflineFriends));
                }
                self.server_notice = None;
                self.server_invite = code;
            }
            Message::ToggleRevealInvite => {
                self.reveal_room_code = !self.reveal_room_code;
            }
            Message::PasteInvite
                if self.screen.is_none()
                    && !self.starting
                    && self.session.is_none()
                    && !self.server_connecting =>
            {
                return iced::clipboard::read().map(Message::ClipboardInvite);
            }
            Message::ClipboardInvite(clip) => {
                let Some(raw) = clip else {
                    if self.mode == Mode::Servers {
                        self.server_notice = Some(Copy::PasteEmpty);
                    } else {
                        self.friends_notice = Some(Copy::PasteEmpty);
                    }
                    return Task::none();
                };
                let Some(parsed) = kr_p2p::extract_invite(&raw) else {
                    if self.mode == Mode::Servers {
                        self.server_notice = Some(Copy::PasteEmpty);
                    } else {
                        self.friends_notice = Some(Copy::PasteEmpty);
                    }
                    return Task::none();
                };
                return self.dispatch_parsed_invite(parsed);
            }
            Message::FriendsFind
                if !self.friends_finding && !self.starting && self.session.is_none() =>
            {
                self.friends_finding = true;
                self.friends_notice = None;
                return Task::perform(
                    async { friends::discover().await.unwrap_or_default() },
                    Message::FriendsFound,
                );
            }
            Message::FriendsFound(rooms) => {
                self.friends_finding = false;
                if rooms.is_empty()
                    && self.mode == Mode::OfflineFriends
                    && !self.starting
                    && self.session.is_none()
                {
                    self.friends_notice = Some(Copy::FriendsNone);
                }
                self.friends_list = rooms;
            }
            Message::FriendsHost if self.can_friends() => {
                if let Some(config) = self
                    .config
                    .as_ref()
                    .filter(|cfg| cfg.friends.is_some())
                    .cloned()
                    && self.remember_friends_name()
                {
                    self.starting = true;
                    self.friends_notice = None;
                    let name = self.friends_name.clone();
                    let shop_lang = self.language.id();
                    let bots = self.friends_bots;
                    #[cfg(windows)]
                    let firewall = if !config.state.join("firewall-asked").exists() {
                        let _ = fs::write(config.state.join("firewall-asked"), []);
                        self.update(Message::Desktop(desktop::Action::Firewall))
                    } else {
                        Task::none()
                    };
                    let host = Task::perform(
                        async move {
                            let state = config.state.clone();
                            friends::host(config, name, shop_lang, bots)
                                .await
                                .inspect(|_| diag::record(&state, "o1_host_ok", "ready"))
                                .inspect_err(|err| {
                                    diag::record(&state, "o1_host_error", &err.to_string());
                                })
                                .map_err(|_| ())
                        },
                        Message::FriendsHosted,
                    );
                    #[cfg(windows)]
                    return Task::batch([firewall, host]);
                    #[cfg(not(windows))]
                    return host;
                }
            }
            Message::FriendsHosted(result) => match result {
                Ok(host) if !self.closing => {
                    let route = host.route();
                    self.reveal_room_code = false;
                    self.friends_host = Some(host);
                    return self.launch_friends(route);
                }
                _ => {
                    self.starting = false;
                    self.friends_notice = Some(Copy::FriendsHostBad);
                }
            },
            Message::FriendsJoin if self.can_friends() => {
                if let Some(parsed) = kr_p2p::extract_invite(&self.friends_code)
                    && parsed.is_server()
                {
                    return self.dispatch_parsed_invite(parsed);
                }
                let parsed = match kr_p2p::directory::parse_room_input(&self.friends_code) {
                    Ok(parsed) => parsed,
                    Err(kr_p2p::CodeError::Version(_)) => {
                        self.friends_notice = Some(Copy::FriendsVersion);
                        return Task::none();
                    }
                    Err(_) => {
                        self.friends_notice = Some(Copy::FriendsCodeBad);
                        return Task::none();
                    }
                };
                if !self.remember_friends_name() {
                    return Task::none();
                }
                match parsed {
                    kr_p2p::directory::RoomInput::Direct(direct) => {
                        return self
                            .launch_friends(kr_p2p::room::Route::from_direct_invite(&direct));
                    }
                    kr_p2p::directory::RoomInput::Room(code) => {
                        if let Some(route) = self
                            .friends_list
                            .iter()
                            .find(|room| code.matches_node(room.route.node))
                            .map(|room| room.route.clone())
                        {
                            return self.launch_friends(route);
                        }
                    }
                    kr_p2p::directory::RoomInput::Lan(_) => {}
                }
                self.starting = true;
                self.friends_notice = None;
                let relays = self
                    .config
                    .as_ref()
                    .map(|cfg| cfg.friends_directory.clone())
                    .unwrap_or_default();
                let state = self.config.as_ref().map(|cfg| cfg.state.clone());
                let input = self.friends_code.clone();
                return Task::perform(
                    async move { friends::resolve_code(&input, relays).await },
                    move |route| match route {
                        Some(route) => Message::FriendsSelect(route),
                        None => {
                            if let Some(state) = &state {
                                diag::record(state, "o1_resolve_none", "no room route found");
                            }
                            Message::FriendsLaunch(Err(StartError::Launch))
                        }
                    },
                );
            }
            Message::FriendsSelect(route) if self.can_friends() && self.remember_friends_name() => {
                self.friends_code = kr_p2p::Invite::room(route.node).to_string();
                return self.launch_friends(route);
            }
            Message::FriendsSelect(route)
                if self.starting && self.session.is_none() && !self.closing =>
            {
                return self.launch_friends(route);
            }
            Message::FriendsSelect(_) if self.closing => self.starting = false,
            Message::FriendsLaunch(result) => {
                self.starting = false;
                match result {
                    Ok(session) => {
                        self.session = Some(session);
                        if self.closing {
                            self.stop_game();
                        } else {
                            return self.minimize_for_game();
                        }
                    }
                    Err(error) => {
                        self.friends_host = None;
                        self.friends_notice = Some(match error {
                            StartError::Version => Copy::FriendsVersion,
                            StartError::Integrity => Copy::FilesBad,
                            StartError::WritableFiles => Copy::WriteBad,
                            StartError::Launch => Copy::FriendsUnavailable,
                        });
                    }
                }
            }
            Message::FriendsCopy => {
                if let Some(host) = &self.friends_host {
                    self.friends_notice = Some(Copy::Copied);
                    return iced::clipboard::write(host.code());
                }
            }
            Message::FriendsCopyDirect => {
                if let Some(code) = self
                    .friends_host
                    .as_ref()
                    .and_then(friends::Host::direct_code)
                {
                    self.friends_notice = Some(Copy::Copied);
                    return iced::clipboard::write(code);
                }
            }
            Message::Desktop(action) => {
                #[cfg(windows)]
                if matches!(action, desktop::Action::Firewall) {
                    if self.firewall_busy {
                        return Task::none();
                    }
                    self.firewall_busy = true;
                }
                if let Some(c) = self.config.clone() {
                    let support_ctx = diag::SupportContext {
                        language: Some(self.language.id().to_string()),
                        display_mode: Some(
                            self.launch_options.display_mode.env_value().to_string(),
                        ),
                        display_compat: Some(self.launch_options.display_compat),
                        ime_guard: Some(self.launch_options.ime_guard),
                        mode: Some(match self.mode {
                            Mode::Servers => "servers".to_string(),
                            Mode::OfflineFriends => "friends".to_string(),
                        }),
                        wine_version: None,
                        calog_path: Some(c.installation.join(self.language.id()).join("CALog.log")),
                    };
                    self.modal_notice = None;
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || {
                                desktop::run(c.clone(), action, support_ctx)
                                    .inspect_err(|err| {
                                        diag::record(
                                            &c.state,
                                            "desktop_error",
                                            &format!("{action:?}: {err}"),
                                        );
                                    })
                                    .is_ok()
                            })
                            .await
                            .unwrap_or(false)
                        },
                        move |ok| Message::DesktopDone(action, ok),
                    );
                }
            }
            Message::DesktopDone(_action, ok) => {
                #[cfg(windows)]
                if matches!(_action, desktop::Action::Firewall) {
                    self.firewall_busy = false;
                    let notice = if ok {
                        Copy::FirewallOk
                    } else {
                        Copy::FirewallBad
                    };
                    if self.screen == Some(Screen::Settings) {
                        self.modal_notice = Some((notice, !ok));
                    } else if !ok && self.friends_notice.is_none() {
                        self.friends_notice = Some(notice);
                    }
                    return Task::none();
                }
                if !ok && matches!(_action, desktop::Action::Release) {
                    self.show(Some(Screen::Help(guide::Section::Version)));
                    self.modal_notice = Some((Copy::ReleaseError, true));
                } else if !ok {
                    self.modal_notice = Some((Copy::OpenBad, true));
                }
                #[cfg(windows)]
                if ok && matches!(_action, desktop::Action::Shortcut) {
                    self.modal_notice = Some((Copy::ShortcutOk, false));
                }
            }
            Message::Stop => {
                self.auto_minimized = false;
                self.focus_notice = None;
                self.game_focus_lost = false;
                self.stop_game();
                self.friends_host = None;
                self.friends_notice = None;
            }
            Message::Close => {
                self.closing = true;
                self.auto_minimized = false;
                self.focus_notice = None;
                self.game_focus_lost = false;
                self.stop_game();
                self.friends_host = None;
                if !self.starting && self.session.is_none() && self.files != Files::Checking {
                    return iced::exit();
                }
            }
            Message::MinimizedState(Some(true))
                if !self.hidden_to_tray && !self.closing && self.tray.is_some() =>
            {
                return self.hide_to_tray();
            }
            Message::MinimizedState(_) => {}
            Message::WindowFocus(focused) => {
                if focused {
                    if should_warn_on_focus_return(
                        focused,
                        self.session.is_some(),
                        self.game_focus_lost,
                    ) {
                        self.focus_notice = Some(Copy::GameFocusHint);
                        self.game_focus_lost = false;
                    }
                } else if self.session.is_some() {
                    self.game_focus_lost = true;
                }
            }
            Message::Tick => {
                self.tick = self.tick.wrapping_add(1);
                let mut tasks = Vec::new();
                if self.starting || self.files == Files::Checking || self.server_connecting {
                    self.paint = self.paint.wrapping_add(1);
                }
                if self.pending_focus_ticks > 0
                    && !self.hidden_to_tray
                    && !self.closing
                    && let Some(id) = self.window_id
                {
                    self.pending_focus_ticks -= 1;
                    // Deferred focus after `Mode::Windowed` lets X11 finish mapping
                    // (`Visibility::YesWait` -> `Visibility::Yes`) so `_NET_ACTIVE_WINDOW`
                    // actually raises the window instead of being silently dropped by winit.
                    tasks.push(window::minimize(id, false));
                    tasks.push(window::gain_focus(id));
                }
                if let Some(tray) = self.tray.as_ref() {
                    for action in tray.drain() {
                        match action {
                            tray::TrayAction::Show => {
                                tasks.push(self.restore_window());
                            }
                            tray::TrayAction::Quit => {
                                return self.update(Message::Close);
                            }
                        }
                    }
                    let in_grace = self
                        .restore_grace_until
                        .is_some_and(|until| Instant::now() < until);
                    if !self.hidden_to_tray
                        && !self.closing
                        && !in_grace
                        && let Some(id) = self.window_id
                    {
                        tasks.push(window::is_minimized(id).map(Message::MinimizedState));
                    }
                }
                if !self.closing
                    && let Some(cfg) = &self.config
                {
                    let trigger = cfg.state.join("open_register.trigger");
                    if trigger.exists() {
                        let _ = fs::remove_file(&trigger);
                        self.mode = Mode::Servers;
                        self.show(Some(Screen::Register));
                        self.paint = self.paint.wrapping_add(1);
                        tasks.push(self.restore_window());
                    }
                }
                if self
                    .friends_host
                    .as_ref()
                    .is_some_and(|host| !host.healthy())
                {
                    self.friends_host = None;
                    self.stop_game();
                    self.friends_notice = Some(Copy::FriendsHostBad);
                    self.paint = self.paint.wrapping_add(1);
                }
                if let Some(until) = self.minimize_at
                    && Instant::now() >= until
                {
                    self.minimize_at = None;
                    if self.session.is_some()
                        && should_minimize_for_game(self.auto_minimize, self.closing)
                        && self.window_id.is_some()
                    {
                        self.auto_minimized = true;
                        tasks.push(self.hide_to_tray());
                    }
                }
                let finished = self.session.as_ref().and_then(|s| s.0.lock().ok()?.poll());
                if let Some(end) = finished {
                    self.session = None;
                    self.focus_notice = None;
                    self.game_focus_lost = false;
                    self.minimize_at = None;
                    self.friends_host = None;
                    self.paint = self.paint.wrapping_add(1);
                    if self
                        .server_bridge
                        .as_ref()
                        .is_some_and(|bridge| !bridge.is_alive())
                    {
                        self.server_bridge = None;
                        self.server = Server::Checking;
                    }
                    if !self.closing && self.mode == Mode::OfflineFriends {
                        match end {
                            game::End::RoomClosed | game::End::SessionEnded => {
                                self.friends_notice = Some(Copy::FriendsClosed)
                            }
                            game::End::Failed => {
                                self.friends_notice = Some(Copy::GameClosedUnexpectedly)
                            }
                            game::End::Stopped => {}
                        }
                    } else if !self.closing {
                        self.launch_error = match end {
                            game::End::SessionEnded => Some(Copy::SessionEnded),
                            game::End::RoomClosed => Some(Copy::FriendsClosed),
                            game::End::Failed => Some(Copy::GameClosedUnexpectedly),
                            game::End::Stopped => None,
                        };
                        if matches!(end, game::End::Failed | game::End::Stopped) {
                            // Verify server bridge health after stop or unexpected drop.
                            tasks.push(self.check_server());
                        }
                    }
                    tasks.push(self.restore_after_game());
                }
                if self.closing
                    && self.session.is_none()
                    && !self.starting
                    && self.files != Files::Checking
                {
                    return iced::exit();
                }
                if self.tick.is_multiple_of(20) {
                    tasks.push(self.check_server());
                }
                return Task::batch(tasks);
            }
            Message::AnimationTick => {
                if self.animated.is_some() && !self.hidden_to_tray && !self.closing {
                    self.animation_phase += 0.04;
                }
            }
            Message::AnimationStyle(style) => {
                self.animation_style = style;
                self.preference_error = !save_preference(
                    self.config.as_ref().map(|c| c.state.as_path()),
                    ANIMATION_STYLE_FILE,
                    style.id(),
                );
            }
            _ => {}
        }
        Task::none()
    }

    fn can_friends(&self) -> bool {
        self.friends_editable() && self.files == Files::Ready
    }

    fn friends_editable(&self) -> bool {
        self.mode == Mode::OfflineFriends
            && self.config.is_some()
            && !self.starting
            && self.session.is_none()
            && self.screen.is_none()
            && !self.closing
    }

    fn save_friends_bots(&mut self) {
        self.preference_error = !save_preference(
            self.config.as_ref().map(|c| c.state.as_path()),
            FRIENDS_BOTS_FILE,
            self.friends_bots,
        );
    }

    fn remember_friends_name(&mut self) -> bool {
        if !kr_tunnel::prelogin::friends::valid_name(self.friends_name.trim()) {
            self.friends_notice = Some(Copy::FriendsNameBad);
            return false;
        }
        self.friends_name = self.friends_name.trim().to_owned();
        self.preference_error = !save_preference(
            self.config.as_ref().map(|c| c.state.as_path()),
            "friends-name.json",
            &self.friends_name,
        );
        true
    }

    fn launch_friends(&mut self, route: kr_p2p::room::Route) -> Task<Message> {
        let Some(config) = self.config.clone() else {
            return Task::none();
        };
        let guest = friends::guest(&config, route, self.friends_name.trim().into());
        let config = config.with_launch_options(self.launch_options);
        self.starting = true;
        self.friends_notice = None;
        let language = self.language;
        Task::perform(
            async move {
                let guest = guest.map_err(|_| StartError::Launch)?;
                tokio::task::spawn_blocking(move || game::start_mode(config, language, Some(guest)))
                    .await
                    .unwrap_or(Err(StartError::Launch))
            },
            Message::FriendsLaunch,
        )
    }

    fn stop_game(&self) {
        if let Some(session) = &self.session
            && let Ok(mut owned) = session.0.lock()
        {
            owned.request_stop();
        }
    }

    fn hide_to_tray(&mut self) -> Task<Message> {
        let Some(id) = self.window_id else {
            return Task::none();
        };
        if self.tray.is_some() {
            self.hidden_to_tray = true;
            Task::batch([
                window::minimize(id, false),
                window::set_mode(id, window::Mode::Hidden),
            ])
        } else {
            window::minimize(id, true)
        }
    }

    fn restore_window(&mut self) -> Task<Message> {
        let Some(id) = self.window_id else {
            return Task::none();
        };
        self.hidden_to_tray = false;
        self.auto_minimized = false;
        self.minimize_at = None;
        self.restore_grace_until = Some(Instant::now() + Duration::from_millis(2500));
        self.pending_focus_ticks = 3;
        self.paint = self.paint.wrapping_add(1);
        Task::batch([
            window::set_mode(id, window::Mode::Windowed),
            window::minimize(id, false),
            window::gain_focus(id),
        ])
    }

    fn minimize_for_game(&mut self) -> Task<Message> {
        if should_minimize_for_game(self.auto_minimize, self.closing) && self.window_id.is_some() {
            // Wait 2.5s before tucking into tray so failed/aborted launches never vanish abruptly.
            self.minimize_at = Some(Instant::now() + Duration::from_millis(2500));
        }
        Task::none()
    }

    fn restore_after_game(&mut self) -> Task<Message> {
        let was_hidden = std::mem::take(&mut self.auto_minimized) || self.hidden_to_tray;
        if should_restore_after_game(was_hidden, self.closing) && self.window_id.is_some() {
            return self.restore_window();
        }
        Task::none()
    }
}

fn keys(event: Event, status: event::Status, _: window::Id) -> Option<Message> {
    if let Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(key),
        modifiers,
        ..
    }) = event
    {
        use keyboard::key::Named;
        return match key {
            Named::Enter if modifiers.is_empty() && status == event::Status::Ignored => {
                Some(Message::Play)
            }
            Named::Escape if modifiers.is_empty() => Some(Message::Dismiss),
            Named::Tab if modifiers.is_empty() || modifiers == keyboard::Modifiers::SHIFT => {
                Some(Message::Tab(modifiers.shift()))
            }
            _ => None,
        };
    }
    None
}

fn window_focus(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    match event {
        Event::Window(window::Event::Focused) => Some(Message::WindowFocus(true)),
        Event::Window(window::Event::Unfocused) => Some(Message::WindowFocus(false)),
        _ => None,
    }
}

#[cfg(unix)]
fn terminate() -> Subscription<Message> {
    Subscription::run(|| {
        iced::futures::stream::once(async {
            use tokio::signal::unix::{SignalKind, signal};
            if let Ok(mut sigterm) = signal(SignalKind::terminate()) {
                sigterm.recv().await;
                Message::Close
            } else {
                std::future::pending().await
            }
        })
    })
}

fn window_view(player: &Player, _: window::Id) -> iced::Element<'_, Message> {
    player.view()
}

fn main() -> iced::Result {
    iced::daemon(Player::boot, Player::update, window_view)
        .title(|player: &Player, _| player.language.get(Copy::Title).to_owned())
        .theme(|_: &Player, _| Theme::Dark)
        .style(|player: &Player, theme: &Theme| {
            look::surface(theme, player.screen.is_some(), player.paint)
        })
        .subscription(|_| {
            Subscription::batch([
                #[cfg(unix)]
                terminate(),
                iced::time::every(Duration::from_millis(250)).map(|_| Message::Tick),
                iced::time::every(Duration::from_millis(40)).map(|_| Message::AnimationTick),
                window::close_requests().map(|_| Message::Close),
                window::resize_events().map(|(_, size)| Message::Resize(size)),
                event::listen_with(keys),
                event::listen_with(window_focus),
            ])
        })
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_fits_short_monitors_without_changing_aspect() {
        assert_eq!(fitted_window(iced::Size::new(1600.0, 1000.0)), WINDOW_SIZE);
        let small = fitted_window(iced::Size::new(1024.0, 768.0));
        assert_eq!((small.width, small.height), (1024.0, 576.0));
        assert!(
            (small.width / small.height - WINDOW_SIZE.width / WINDOW_SIZE.height).abs() < 0.002
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_launcher_disables_ole_drag_and_drop() {
        assert!(!window_platform_settings().drag_and_drop);
    }

    #[test]
    fn play_is_enabled_only_for_ready_online_files_and_server() {
        let states = [
            (
                Mode::Servers,
                Files::Ready,
                Server::Ready(4),
                false,
                false,
                false,
                PlayState::Ready,
            ),
            (
                Mode::OfflineFriends,
                Files::Ready,
                Server::Ready(4),
                false,
                false,
                false,
                PlayState::Inactive,
            ),
            (
                Mode::Servers,
                Files::Checking,
                Server::Ready(4),
                false,
                false,
                false,
                PlayState::Checking,
            ),
            (
                Mode::Servers,
                Files::Error,
                Server::Ready(4),
                false,
                false,
                false,
                PlayState::Error,
            ),
            (
                Mode::Servers,
                Files::Ready,
                Server::Offline,
                false,
                false,
                false,
                PlayState::WaitingForServer,
            ),
            (
                Mode::Servers,
                Files::Ready,
                Server::Ready(4),
                true,
                false,
                false,
                PlayState::Starting,
            ),
            (
                Mode::Servers,
                Files::Ready,
                Server::Ready(4),
                false,
                true,
                false,
                PlayState::Running,
            ),
            (
                Mode::Servers,
                Files::Ready,
                Server::Ready(4),
                false,
                false,
                true,
                PlayState::Error,
            ),
        ];
        for (mode, files, server, starting, running, error, expected) in states {
            assert_eq!(
                play_state(mode, files, server, starting, running, error),
                expected
            );
        }
    }

    #[test]
    fn invalid_initial_installation_is_repaired_once_before_error() {
        assert!(should_auto_repair(false, false, false));
        assert!(!should_auto_repair(false, true, false));
        assert!(!should_auto_repair(true, false, false));
        assert!(!should_auto_repair(false, false, true));
    }

    #[test]
    fn remembers_both_choices_and_defaults_on_missing_or_bad_state() {
        let path = std::env::temp_dir().join(format!(
            "kr-player-choice-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        let root = Some(path.as_path());
        assert_eq!(preference::<Language>(root, "language.json"), Language::Vi);
        assert!(save_preference(root, "mode.json", Mode::OfflineFriends));
        assert!(save_preference(root, "language.json", Language::Ko));
        assert_eq!(preference::<Mode>(root, "mode.json"), Mode::OfflineFriends);
        assert_eq!(preference::<Language>(root, "language.json"), Language::Ko);
        let custom_bots = friends::BotOptions {
            mode: friends::BotMode::RoomOnly,
            initial_bots: friends::InitialBots::Seven,
            difficulty: friends::BotDifficulty::Pro,
        };
        assert_eq!(
            preference::<friends::BotOptions>(root, FRIENDS_BOTS_FILE),
            friends::BotOptions::default()
        );
        assert!(save_preference(root, FRIENDS_BOTS_FILE, custom_bots));
        assert_eq!(
            preference::<friends::BotOptions>(root, FRIENDS_BOTS_FILE),
            custom_bots
        );
        fs::write(path.join(FRIENDS_BOTS_FILE), b"{\"initial_bots\":99}").unwrap();
        assert_eq!(
            preference::<friends::BotOptions>(root, FRIENDS_BOTS_FILE),
            friends::BotOptions::default()
        );
        fs::write(path.join("mode.json"), b"bad JSON").unwrap();
        assert_eq!(preference::<Mode>(root, "mode.json"), Mode::Servers);
        fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn account_form_supplies_inline_errors_until_the_request_is_complete() {
        let mut form = Form::default();
        assert!(matches!(
            form.error(Screen::Register),
            Some(Copy::LoginHint)
        ));
        form.login = "fixture_player".into();
        assert!(matches!(form.error(Screen::Register), Some(Copy::NameHint)));
        form.display_name = "Bạn ơi".into();
        assert!(matches!(
            form.error(Screen::Register),
            Some(Copy::PasswordHint)
        ));
        form.password = Zeroizing::new("fixture-only-password".into());
        assert!(form.error(Screen::Register).is_none());
        assert!(matches!(form.error(Screen::Recover), Some(Copy::CodeHint)));
        form.code = Zeroizing::new("ab".repeat(32));
        assert!(form.error(Screen::Recover).is_none());
    }

    #[test]
    fn friends_inputs_remain_editable_when_files_are_pending_or_errored() {
        let (mut player, _) = Player::boot();
        player.config = Some(
            serde_json::from_str(&format!(
                r#"{{"companion":"bin/kr-prelogin","ports":[3808],"bundle":".","manifest_sha256":"{}","installation":"game","state":"state"}}"#,
                "0".repeat(64)
            ))
            .unwrap(),
        );
        player.mode = Mode::OfflineFriends;
        player.files = Files::Error;
        assert!(player.friends_editable());
        assert!(!player.can_friends());
        player.files = Files::Ready;
        assert!(player.friends_editable());
        assert!(player.can_friends());
    }

    #[test]
    fn tray_and_unexpected_exit_copy_exist_in_all_languages_and_modal_has_no_shadow() {
        for lang in Language::ALL {
            assert!(!lang.get(Copy::GameClosedUnexpectedly).is_empty());
            assert!(!lang.get(Copy::TrayOpen).is_empty());
            assert!(!lang.get(Copy::TrayQuit).is_empty());
        }
        let style = look::modal(&Theme::Dark);
        assert_eq!(style.shadow.blur_radius, 0.0);
    }

    #[test]
    fn recovery_errors_keep_an_actionable_translation_in_all_languages() {
        for lang in Language::ALL {
            for copy in [
                Copy::FilesBad,
                Copy::StartBad,
                Copy::WriteBad,
                Copy::GameClosedUnexpectedly,
                Copy::SessionEnded,
                Copy::FriendsUnavailable,
                Copy::InviteUnavailable,
                Copy::AccountBad,
                Copy::GameFocusHint,
            ] {
                assert!(!lang.get(copy).trim().is_empty());
            }
        }
    }

    #[test]
    fn auto_minimize_defaults_on_persists_and_respects_closing() {
        assert!(should_minimize_for_game(true, false));
        assert!(!should_minimize_for_game(false, false));
        assert!(!should_minimize_for_game(true, true));
        assert!(should_restore_after_game(true, false));
        assert!(!should_restore_after_game(false, false));
        assert!(!should_restore_after_game(true, true));

        let path = std::env::temp_dir().join(format!(
            "kr-player-automin-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        let root = Some(path.as_path());
        assert!(read_preference::<bool>(root, AUTO_MINIMIZE_FILE).unwrap_or(true));
        assert!(save_preference(root, AUTO_MINIMIZE_FILE, false));
        assert!(!read_preference::<bool>(root, AUTO_MINIMIZE_FILE).unwrap_or(true));
        assert!(save_preference(root, AUTO_MINIMIZE_FILE, true));
        assert!(read_preference::<bool>(root, AUTO_MINIMIZE_FILE).unwrap_or(true));
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn invited_server_without_bridge_resets_stale_ready_state() {
        let (mut player, _) = Player::boot();
        let invite =
            kr_p2p::Invite::server(kr_p2p::SecretKey::generate().public(), b"fixture-cert");
        let id = invite.to_string();
        player.mode = Mode::Servers;
        player.config = Some(
            serde_json::from_str(&format!(
                r#"{{"companion":"bin/kr-prelogin","ports":[3808],"bundle":".","manifest_sha256":"{}","installation":"game","state":"state"}}"#,
                "0".repeat(64)
            ))
            .unwrap(),
        );
        player.files = Files::Ready;
        player.catalog = vec![servers::Entry::invited(&id, "Test".into()).unwrap()];
        player.server_prefs.selected = Some(id);
        player.server_bridge = None;
        player.server = Server::Ready(41);

        assert!(player.selected_config().is_none());
        let _ = player.update(Message::Play);
        assert_eq!(player.server, Server::Checking);
        assert!(player.server_connecting);
    }

    #[test]
    fn focus_return_warning_requires_a_running_game_and_a_real_focus_loss() {
        assert!(!should_warn_on_focus_return(false, true, true));
        assert!(!should_warn_on_focus_return(true, false, true));
        assert!(!should_warn_on_focus_return(true, true, false));
        assert!(should_warn_on_focus_return(true, true, true));
        for language in Language::ALL {
            assert!(!language.get(Copy::GameFocusHint).is_empty());
        }
    }
}
