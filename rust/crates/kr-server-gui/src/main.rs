//! Unified BoomServer Desktop GUI for Windows and Linux (`iced` + `kr_service::self_host`).
//! Provides Run/Stop, Server Name, short `SV-…` / offline `S1-…` invites, 1-click Copy,
//! GM Web Admin launch, manual backups, log & data folder access, trilingual VI/EN/KO UI,
//! live Unlock All toggle, Per-Monitor V2 HiDPI crisp rendering, and invite rotation with
//! clean shutdown.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![deny(unsafe_code)]

mod look;
mod strings;
mod tray;

use iced::{
    Alignment, Element, Length, Size, Subscription, Task, Theme,
    widget::{
        Space, button, checkbox, column, container, image, row, scrollable, stack, text, text_input,
    },
    window,
};
use kr_service::self_host::{self, Action, Phase, Preferences, Settings, Status};
#[cfg(not(windows))]
use std::process::{Command, Stdio};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use strings::Language;
use tokio::sync::{mpsc, watch};

const WINDOW_SIZE: Size = Size::new(660.0, 560.0);
const WINDOW_MIN: Size = Size::new(580.0, 480.0);
const COPIED_FOR: Duration = Duration::from_secs(2);
const LOG_LIMIT: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Main,
    Settings,
}

#[derive(Clone, Debug)]
enum Message {
    WindowOpened(window::Id),
    Tick,
    MinimizedState(Option<bool>),
    HideToTray,
    ConfirmCloseStop,
    CancelClose,
    NameChanged(String),
    ToggleRun,
    CopyInvite,
    CopyFullInvite,
    CopyStatusText,
    OpenAdmin,
    BackupNow,
    OpenLog,
    OpenDataFolder,
    OpenSettings,
    BackToMain,
    SetLanguage(Language),
    ToggleUnlockAll(bool),
    ToggleShowFullInvite(bool),
    BackupFolderInputChanged(String),
    SaveBackupFolder,
    ClearBackupFolder,
    RequestRotate,
    ConfirmRotate,
    CancelRotate,
    CloseRequested,
}

struct RunningServer {
    actions: mpsc::Sender<Action>,
    status: watch::Receiver<Status>,
    outcome: Arc<Mutex<Option<Result<(), String>>>>,
    thread: Option<JoinHandle<()>>,
    stopping: bool,
    last_backups: u64,
    last_phase: Phase,
    last_ready: bool,
    last_relay: bool,
}

struct OfflineBackupTask {
    result: Arc<Mutex<Option<Result<PathBuf, String>>>>,
    thread: Option<JoinHandle<()>>,
}

struct ServerGuiApp {
    root: PathBuf,
    state: PathBuf,
    lang: Language,
    screen: Screen,
    preferences: Preferences,
    server_name: String,
    backup_folder_input: String,
    show_full_invite: bool,
    confirm_rotate: bool,
    cached_short_invite: String,
    cached_full_invite: String,
    status: Status,
    running: Option<RunningServer>,
    offline_backup: Option<OfflineBackupTask>,
    error: String,
    failed_phase: Phase,
    notice: String,
    copied_until: Option<Instant>,
    copied_full_until: Option<Instant>,
    exit_after_stop: bool,
    confirm_close: bool,
    window_id: Option<window::Id>,
    tray: Option<tray::TrayHandle>,
    hidden_to_tray: bool,
    restore_grace_until: Option<Instant>,
    paint: u8,
}

fn default_state_dir() -> io::Result<PathBuf> {
    if let Some(val) = env::var_os("BOOM_STATE").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(val));
    }
    #[cfg(windows)]
    {
        if let Some(local) = env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(local);
            if p.is_absolute() {
                return Ok(p.join("BoomServer"));
            }
        }
        if let Some(profile) = env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(profile);
            if p.is_absolute() {
                return Ok(p.join("AppData").join("Local").join("BoomServer"));
            }
        }
        Err(io::Error::other(
            "cannot determine BoomServer state directory (set BOOM_STATE or LOCALAPPDATA)",
        ))
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(xdg);
            if p.is_absolute() {
                return Ok(p.join("BoomServer"));
            }
        }
        if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(home);
            if p.is_absolute() {
                return Ok(p.join(".local").join("share").join("BoomServer"));
            }
        }
        Err(io::Error::other(
            "cannot determine BoomServer state directory (set BOOM_STATE or HOME)",
        ))
    }
}

fn is_bundle_root(path: &Path) -> bool {
    path.join("manifest.json").is_file() && path.join("kr-package.py").is_file()
}

fn discover_bundle_root(exe_path: &Path) -> Option<PathBuf> {
    if let Some(env_root) = env::var_os("BOOM_ROOT").filter(|v| !v.is_empty()) {
        let candidate = PathBuf::from(env_root);
        if is_bundle_root(&candidate) {
            return Some(candidate);
        }
    }
    let exe_dir = exe_path.parent()?;
    if is_bundle_root(exe_dir) {
        return Some(exe_dir.to_path_buf());
    }
    if let Some(parent) = exe_dir.parent()
        && is_bundle_root(parent)
    {
        return Some(parent.to_path_buf());
    }
    None
}

fn log_path(state: &Path) -> PathBuf {
    state.join("boom-server.log")
}

fn append_log(state: &Path, line: &str) {
    let path = log_path(state);
    if fs::metadata(&path)
        .map(|m| m.len() >= LOG_LIMIT)
        .unwrap_or(false)
    {
        let _ = fs::remove_file(&path);
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{ts}] {line}");
    }
}

#[cfg(not(windows))]
fn open_with_system(target: &str) -> io::Result<()> {
    Command::new("xdg-open")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn open_with_system(target: &str) -> io::Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = OsStr::new("open").encode_wide().chain([0]).collect();
    let file: Vec<u16> = OsStr::new(target).encode_wide().chain([0]).collect();
    // SAFETY: Null-terminated UTF-16 buffers outlive the Win32 call.
    let rc = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize
    };
    if rc <= 32 {
        Err(io::Error::other(format!("ShellExecuteW failed ({rc})")))
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn window_platform_settings() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific {
        drag_and_drop: false,
        ..Default::default()
    }
}

#[cfg(not(windows))]
fn window_platform_settings() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific::default()
}

fn sync_unlock_all_sqlite(state: &Path, enabled: bool) {
    let db = state.join("accounts.sqlite");
    if db.is_file()
        && let Ok(mut store) = kr_service::accounts::Store::open_existing(&db)
    {
        let admin = kr_service::accounts::Admin {
            actor: "boom-server-gui",
            reason: "gui:toggle_unlock_all",
        };
        let _ = store.set_unlock_all_override(&admin, enabled, None);
    }
}

fn build_app() -> ServerGuiApp {
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("BoomServer"));
    let root = discover_bundle_root(&exe)
        .or_else(|| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let state = default_state_dir().unwrap_or_else(|_| PathBuf::from("/tmp/BoomServer"));
    let _ = self_host::state_dir(&state);

    let mut preferences = self_host::preferences(&state).unwrap_or_default();
    if self_host::unlock_all_from_environment() {
        preferences.unlock_all = true;
    }
    let lang = preferences
        .language
        .as_deref()
        .and_then(Language::from_code)
        .unwrap_or_else(Language::detect_system);
    let server_name = self_host::settings(&state)
        .ok()
        .flatten()
        .map(|s| s.name)
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Boom Server".to_owned());
    let backup_folder_input = preferences
        .backup_folder
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let cached_short_invite = self_host::short_invite(&state).unwrap_or_default();
    let cached_full_invite = self_host::invite(&state).unwrap_or_default();

    let mut error = String::new();
    if !is_bundle_root(&root) {
        error = format!(
            "Bundle files (manifest.json / kr-package.py) not found at {}",
            root.display()
        );
    }

    let tray = tray::TrayHandle::spawn(
        look::server_icon_rgba(),
        tray::TrayLabels {
            title: lang.tr(strings::TITLE).to_owned(),
            open: lang.tr(strings::TRAY_OPEN).to_owned(),
            copy_invite: lang.tr(strings::COPY_TEXT).to_owned(),
            quit: lang.tr(strings::TRAY_QUIT).to_owned(),
        },
    );

    ServerGuiApp {
        root,
        state,
        lang,
        screen: Screen::Main,
        preferences,
        server_name,
        backup_folder_input,
        show_full_invite: false,
        confirm_rotate: false,
        cached_short_invite,
        cached_full_invite,
        status: Status::default(),
        running: None,
        offline_backup: None,
        error,
        failed_phase: Phase::Idle,
        notice: String::new(),
        copied_until: None,
        copied_full_until: None,
        exit_after_stop: false,
        confirm_close: false,
        window_id: None,
        tray,
        hidden_to_tray: false,
        restore_grace_until: None,
        paint: 0,
    }
}

impl ServerGuiApp {
    fn boot() -> (Self, Task<Message>) {
        let mut app = build_app();
        let (id, open) = window::open(window::Settings {
            size: WINDOW_SIZE,
            min_size: Some(WINDOW_MIN),
            resizable: true,
            position: window::Position::Centered,
            icon: look::window_icon(),
            exit_on_close_request: false,
            platform_specific: window_platform_settings(),
            ..Default::default()
        });
        app.window_id = Some(id);
        (app, open.map(Message::WindowOpened))
    }

    fn hide_to_tray_task(&mut self) -> Task<Message> {
        self.confirm_close = false;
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

    fn restore_from_tray_task(&mut self) -> Task<Message> {
        let Some(id) = self.window_id else {
            return Task::none();
        };
        self.hidden_to_tray = false;
        self.restore_grace_until = Some(Instant::now() + Duration::from_millis(600));
        self.paint = self.paint.wrapping_add(1);
        Task::batch([
            window::set_mode(id, window::Mode::Windowed),
            window::minimize(id, false),
            window::gain_focus(id),
        ])
    }

    fn tr(&self, t: strings::Text) -> &'static str {
        self.lang.tr(t)
    }

    fn title(&self) -> String {
        let base = self.tr(strings::TITLE);
        if self.status.ready {
            format!("{base} — {}", self.tr(strings::RUNNING))
        } else {
            base.to_owned()
        }
    }

    fn current_short_invite(&self) -> &str {
        if !self.status.short_invite.is_empty() {
            &self.status.short_invite
        } else {
            &self.cached_short_invite
        }
    }

    fn current_full_invite(&self) -> &str {
        if !self.status.invite.is_empty() {
            &self.status.invite
        } else {
            &self.cached_full_invite
        }
    }

    fn active_invite(&self) -> &str {
        if self.show_full_invite {
            self.current_full_invite()
        } else {
            let short = self.current_short_invite();
            if short.is_empty() {
                self.current_full_invite()
            } else {
                short
            }
        }
    }

    fn start_server(&mut self) {
        if self.running.is_some() {
            return;
        }
        let name = self.server_name.trim().to_owned();
        let settings = Settings {
            name: name.clone(),
            game: self_host::game_from_environment(),
        };
        if settings.validate().is_err() {
            self.error = self.tr(strings::INVALID_NAME).to_owned();
            return;
        }
        if let Err(err) = self_host::state_dir(&self.state) {
            self.error = err.to_string();
            return;
        }
        if let Err(err) = self_host::save_settings(&self.state, &settings) {
            self.error = err.to_string();
            return;
        }
        let bind = match self_host::bind_from_environment() {
            Ok(b) => b,
            Err(err) => {
                self.error = err.to_string();
                return;
            }
        };
        let network = match self_host::network_from_environment() {
            Ok(n) => n,
            Err(err) => {
                self.error = err.to_string();
                return;
            }
        };

        self.server_name = name;
        self.error.clear();
        self.notice.clear();
        self.failed_phase = Phase::Idle;
        self.confirm_rotate = false;
        self.status = Status {
            phase: Phase::Package,
            ..Status::default()
        };
        append_log(
            &self.state,
            &format!(
                "Starting BoomServer (name={:?}, unlock_all={})",
                settings.name, self.preferences.unlock_all
            ),
        );

        let (action_tx, action_rx) = mpsc::channel::<Action>(8);
        let (status_tx, status_rx) = watch::channel(self.status.clone());
        let outcome = Arc::new(Mutex::new(None::<Result<(), String>>));
        let outcome_bg = Arc::clone(&outcome);
        let root = self.root.clone();
        let state = self.state.clone();
        let state_log = self.state.clone();

        let thread = thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(4)
                    .enable_all()
                    .build()
                    .map_err(|e| e.to_string())?;
                runtime
                    .block_on(self_host::listen(
                        root, state, settings, bind, network, action_rx, status_tx,
                    ))
                    .map_err(|e| e.to_string())
            })();
            match &result {
                Ok(()) => append_log(&state_log, "BoomServer stopped cleanly."),
                Err(err) => append_log(&state_log, &format!("BoomServer failed: {err}")),
            }
            if let Ok(mut guard) = outcome_bg.lock() {
                *guard = Some(result);
            }
        });

        self.running = Some(RunningServer {
            actions: action_tx,
            status: status_rx,
            outcome,
            thread: Some(thread),
            stopping: false,
            last_backups: 0,
            last_phase: Phase::Package,
            last_ready: false,
            last_relay: false,
        });
    }

    fn request_stop(&mut self) {
        if let Some(run) = self.running.as_mut()
            && !run.stopping
        {
            run.stopping = true;
            let _ = run.actions.try_send(Action::Stop);
            append_log(&self.state, "Stop requested from Linux BoomServer GUI.");
        }
    }

    fn poll_background(&mut self) -> Task<Message> {
        let now = Instant::now();
        let mut changed = false;
        if self.copied_until.is_some_and(|until| now >= until) {
            self.copied_until = None;
            changed = true;
        }
        if self.copied_full_until.is_some_and(|until| now >= until) {
            self.copied_full_until = None;
            changed = true;
        }

        // Poll offline backup completion if active.
        if let Some(mut task) = self.offline_backup.take() {
            let finished = task.result.lock().ok().and_then(|mut g| g.take());
            if let Some(res) = finished {
                if let Some(h) = task.thread.take() {
                    let _ = h.join();
                }
                match res {
                    Ok(path) => {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        self.notice = format!("{} {name}", self.tr(strings::BACKED_UP));
                        self.error.clear();
                        append_log(
                            &self.state,
                            &format!("Manual backup OK: {}", path.display()),
                        );
                    }
                    Err(err) => {
                        self.error = format!("{} {err}", self.tr(strings::BACKUP_FAILED));
                        append_log(&self.state, &format!("Manual backup failed: {err}"));
                    }
                }
            } else {
                self.offline_backup = Some(task);
            }
        }

        // Poll live server status and exit outcome.
        let lang = self.lang;
        let mut finished_outcome = None;
        if let Some(run) = self.running.as_mut() {
            let latest = run.status.borrow_and_update().clone();
            if latest.phase != run.last_phase {
                run.last_phase = latest.phase;
                if let Some(step) = latest.phase.step() {
                    append_log(
                        &self.state,
                        &format!("Step {step}/{}: {}", Phase::STEPS, latest.phase.label()),
                    );
                }
            }
            if latest.ready != run.last_ready {
                run.last_ready = latest.ready;
                if latest.ready {
                    append_log(
                        &self.state,
                        &format!("Server online (short_invite={})", latest.short_invite),
                    );
                }
            }
            if latest.relay_online != run.last_relay {
                run.last_relay = latest.relay_online;
                append_log(
                    &self.state,
                    &format!("Relay connected: {}", latest.relay_online),
                );
            }
            if latest.backups != run.last_backups {
                run.last_backups = latest.backups;
                if let Some(res) = &latest.backup {
                    match res {
                        Ok(path) => {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.display().to_string());
                            self.notice = format!("{} {name}", lang.tr(strings::BACKED_UP));
                            self.error.clear();
                            append_log(
                                &self.state,
                                &format!("Manual backup OK: {}", path.display()),
                            );
                        }
                        Err(err) => {
                            self.error = format!("{} {err}", lang.tr(strings::BACKUP_FAILED));
                            append_log(&self.state, &format!("Manual backup failed: {err}"));
                        }
                    }
                }
            }
            if !latest.short_invite.is_empty() {
                self.cached_short_invite = latest.short_invite.clone();
            }
            if !latest.invite.is_empty() {
                self.cached_full_invite = latest.invite.clone();
            }
            self.status = latest;

            if let Ok(mut guard) = run.outcome.lock()
                && let Some(outcome) = guard.take()
            {
                finished_outcome = Some(outcome);
            }
        }

        if let Some(outcome) = finished_outcome {
            if let Some(mut run) = self.running.take()
                && let Some(h) = run.thread.take()
            {
                let _ = h.join();
            }
            let last_phase = self.status.phase;
            self.status = Status::default();
            match outcome {
                Ok(()) => {}
                Err(err) => {
                    self.failed_phase = last_phase;
                    self.error = err;
                }
            }
            if self.exit_after_stop {
                return iced::exit();
            }
        }
        if self.running.is_some() || self.offline_backup.is_some() || changed {
            self.paint = self.paint.wrapping_add(1);
        }
        Task::none()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        if !matches!(message, Message::Tick | Message::MinimizedState(_)) {
            self.paint = self.paint.wrapping_add(1);
        }
        match message {
            Message::WindowOpened(id) => {
                self.window_id = Some(id);
                Task::none()
            }
            Message::Tick => {
                let mut tasks = vec![self.poll_background()];
                if let Some(tray) = self.tray.as_ref() {
                    for action in tray.drain() {
                        match action {
                            tray::TrayAction::Show => {
                                tasks.push(self.restore_from_tray_task());
                            }
                            tray::TrayAction::CopyInvite => {
                                let invite = self.active_invite().to_owned();
                                if !invite.is_empty() {
                                    self.copied_until = Some(Instant::now() + COPIED_FOR);
                                    self.paint = self.paint.wrapping_add(1);
                                    tasks.push(iced::clipboard::write(invite));
                                }
                            }
                            tray::TrayAction::Quit => {
                                if self.running.is_some() {
                                    self.confirm_close = true;
                                    tasks.push(self.restore_from_tray_task());
                                } else {
                                    return iced::exit();
                                }
                            }
                        }
                    }
                    let in_grace = self
                        .restore_grace_until
                        .is_some_and(|until| Instant::now() < until);
                    if !self.hidden_to_tray
                        && !self.exit_after_stop
                        && !in_grace
                        && let Some(id) = self.window_id
                    {
                        tasks.push(window::is_minimized(id).map(Message::MinimizedState));
                    }
                }
                Task::batch(tasks)
            }
            Message::MinimizedState(Some(true))
                if !self.hidden_to_tray && !self.exit_after_stop =>
            {
                self.hide_to_tray_task()
            }
            Message::MinimizedState(_) => Task::none(),
            Message::HideToTray => self.hide_to_tray_task(),
            Message::ConfirmCloseStop => {
                self.confirm_close = false;
                if self.running.is_some() {
                    self.exit_after_stop = true;
                    self.request_stop();
                    Task::none()
                } else {
                    iced::exit()
                }
            }
            Message::CancelClose => {
                self.confirm_close = false;
                Task::none()
            }
            Message::NameChanged(value) => {
                if self.running.is_none() {
                    self.server_name = value.chars().take(128).collect();
                }
                Task::none()
            }
            Message::ToggleRun => {
                if self.running.is_some() {
                    self.request_stop();
                } else {
                    self.start_server();
                }
                Task::none()
            }
            Message::CopyInvite => {
                let invite = self.active_invite().to_owned();
                if invite.is_empty() {
                    return Task::none();
                }
                self.copied_until = Some(Instant::now() + COPIED_FOR);
                iced::clipboard::write(invite)
            }
            Message::CopyFullInvite => {
                let invite = self.current_full_invite().to_owned();
                if invite.is_empty() {
                    return Task::none();
                }
                self.copied_full_until = Some(Instant::now() + COPIED_FOR);
                iced::clipboard::write(invite)
            }
            Message::CopyStatusText => {
                let msg = self.status_box_text();
                if msg.is_empty() {
                    Task::none()
                } else {
                    iced::clipboard::write(msg)
                }
            }
            Message::OpenAdmin => {
                match self_host::admin_url(&self.state) {
                    Ok(url) if self_host::is_valid_admin_url(&url) => {
                        match open_with_system(&url) {
                            Ok(()) => {
                                self.notice = self.tr(strings::ADMIN_OPENED).to_owned();
                                self.error.clear();
                            }
                            Err(err) => {
                                self.error = format!("xdg-open: {err}");
                            }
                        }
                    }
                    Ok(_) => {
                        self.error = self.tr(strings::ADMIN_NOT_READY).to_owned();
                    }
                    Err(_) => {
                        self.error = self.tr(strings::ADMIN_NOT_READY).to_owned();
                    }
                }
                Task::none()
            }
            Message::BackupNow => {
                if let Some(run) = self.running.as_ref() {
                    if !run.stopping {
                        let _ = run
                            .actions
                            .try_send(Action::Backup(self.preferences.backup_folder.clone()));
                    }
                } else if self.offline_backup.is_none() {
                    let state = self.state.clone();
                    let folder = self.preferences.backup_folder.clone();
                    let result = Arc::new(Mutex::new(None::<Result<PathBuf, String>>));
                    let result_bg = Arc::clone(&result);
                    let handle = thread::spawn(move || {
                        let res = (|| -> Result<PathBuf, String> {
                            self_host::state_dir(&state).map_err(|e| e.to_string())?;
                            let rt = tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                                .map_err(|e| e.to_string())?;
                            rt.block_on(self_host::backup_to(&state, folder))
                                .map_err(|e| e.to_string())
                        })();
                        if let Ok(mut guard) = result_bg.lock() {
                            *guard = Some(res);
                        }
                    });
                    self.offline_backup = Some(OfflineBackupTask {
                        result,
                        thread: Some(handle),
                    });
                }
                Task::none()
            }
            Message::OpenLog => {
                let _ = self_host::state_dir(&self.state);
                let path = log_path(&self.state);
                if !path.exists() {
                    append_log(&self.state, "BoomServer Linux GUI log opened.");
                }
                if let Err(err) = open_with_system(&path.to_string_lossy()) {
                    self.error = format!("xdg-open: {err}");
                }
                Task::none()
            }
            Message::OpenDataFolder => {
                let _ = self_host::state_dir(&self.state);
                if let Err(err) = open_with_system(&self.state.to_string_lossy()) {
                    self.error = format!("xdg-open: {err}");
                }
                Task::none()
            }
            Message::OpenSettings => {
                self.screen = Screen::Settings;
                self.confirm_rotate = false;
                Task::none()
            }
            Message::BackToMain => {
                self.screen = Screen::Main;
                self.confirm_rotate = false;
                Task::none()
            }
            Message::SetLanguage(lang) => {
                self.lang = lang;
                self.preferences.language = Some(lang.code().to_owned());
                let _ = self_host::save_preferences(&self.state, &self.preferences);
                Task::none()
            }
            Message::ToggleUnlockAll(enabled) => {
                self.preferences.unlock_all = enabled;
                if let Err(err) = self_host::save_preferences(&self.state, &self.preferences) {
                    self.error = err.to_string();
                } else {
                    sync_unlock_all_sqlite(&self.state, enabled);
                    self.error.clear();
                    self.notice = self
                        .tr(if enabled {
                            strings::UNLOCK_SAVED_ON
                        } else {
                            strings::UNLOCK_SAVED_OFF
                        })
                        .to_owned();
                    append_log(
                        &self.state,
                        &format!("Unlock All toggled to {enabled} in Linux GUI."),
                    );
                }
                Task::none()
            }
            Message::ToggleShowFullInvite(show) => {
                self.show_full_invite = show;
                Task::none()
            }
            Message::BackupFolderInputChanged(val) => {
                self.backup_folder_input = val;
                Task::none()
            }
            Message::SaveBackupFolder => {
                let trimmed = self.backup_folder_input.trim();
                if trimmed.is_empty() {
                    self.preferences.backup_folder = None;
                    let _ = self_host::save_preferences(&self.state, &self.preferences);
                    self.notice = self.tr(strings::FOLDER_CLEARED).to_owned();
                    self.error.clear();
                    return Task::none();
                }
                let path = PathBuf::from(trimmed);
                if !path.is_absolute() || !path.is_dir() {
                    self.error = self.tr(strings::INVALID_FOLDER).to_owned();
                    return Task::none();
                }
                self.preferences.backup_folder = Some(path);
                if let Err(err) = self_host::save_preferences(&self.state, &self.preferences) {
                    self.error = err.to_string();
                } else {
                    self.notice = self.tr(strings::FOLDER_SAVED).to_owned();
                    self.error.clear();
                }
                Task::none()
            }
            Message::ClearBackupFolder => {
                self.backup_folder_input.clear();
                self.preferences.backup_folder = None;
                let _ = self_host::save_preferences(&self.state, &self.preferences);
                self.notice = self.tr(strings::FOLDER_CLEARED).to_owned();
                self.error.clear();
                Task::none()
            }
            Message::RequestRotate => {
                if self.running.is_some() {
                    self.confirm_rotate = true;
                }
                Task::none()
            }
            Message::CancelRotate => {
                self.confirm_rotate = false;
                Task::none()
            }
            Message::ConfirmRotate => {
                self.confirm_rotate = false;
                if let Some(run) = self.running.as_ref()
                    && !run.stopping
                {
                    let _ = run.actions.try_send(Action::Rotate);
                    self.notice = self.tr(strings::ROTATING_NOTICE).to_owned();
                    self.error.clear();
                    append_log(&self.state, "Invite rotation requested from Linux GUI.");
                }
                Task::none()
            }
            Message::CloseRequested => {
                if self.running.is_some() && !self.exit_after_stop {
                    self.confirm_close = true;
                    if self.hidden_to_tray {
                        self.restore_from_tray_task()
                    } else {
                        Task::none()
                    }
                } else if self.running.is_some() {
                    Task::none()
                } else {
                    iced::exit()
                }
            }
        }
    }

    fn status_summary(&self) -> (iced::Color, String, String) {
        if let Some(run) = self.running.as_ref() {
            if run.stopping {
                return (
                    look::AMBER,
                    self.tr(strings::STOPPING).to_owned(),
                    String::new(),
                );
            }
            if self.status.ready {
                let net = if !self.status.relay_expected {
                    self.tr(strings::LAN)
                } else if self.status.relay_online {
                    self.tr(strings::RELAY_ON)
                } else {
                    self.tr(strings::RELAY_WAIT)
                };
                let dot = if !self.status.relay_expected || self.status.relay_online {
                    look::GREEN
                } else {
                    look::AMBER
                };
                let detail = format!(
                    "{net}  ·  {} {}  ·  {} {}",
                    self.status.players,
                    self.tr(strings::ONLINE_PLAYERS),
                    self.status.rooms,
                    self.tr(strings::OPEN_ROOMS),
                );
                return (dot, self.tr(strings::RUNNING).to_owned(), detail);
            }
            let detail = match self.status.phase.step() {
                Some(step) => format!(
                    "{} {step}/{}: {}",
                    self.tr(strings::STEP),
                    Phase::STEPS,
                    self.tr(strings::STEPS[usize::from(step - 1)])
                ),
                None => String::new(),
            };
            return (look::AMBER, self.tr(strings::STARTING).to_owned(), detail);
        }
        if !self.error.is_empty() && self.failed_phase != Phase::Idle {
            return (
                look::CORAL,
                self.tr(strings::FAILED).to_owned(),
                String::new(),
            );
        }
        (
            look::GRAY,
            self.tr(strings::STOPPED).to_owned(),
            String::new(),
        )
    }

    fn status_box_text(&self) -> String {
        if !self.error.is_empty() {
            self.error.clone()
        } else if !self.notice.is_empty() {
            self.notice.clone()
        } else if self.status.ready {
            self.tr(strings::READY_HINT).to_owned()
        } else {
            self.tr(strings::IDLE_HINT).to_owned()
        }
    }

    fn header(&self) -> Element<'_, Message> {
        let lang_row = row![
            button(text(strings::LANGUAGE_NAMES[0]).size(12))
                .padding([5, 10])
                .style(look::pill(self.lang == Language::Vi))
                .on_press(Message::SetLanguage(Language::Vi)),
            button(text(strings::LANGUAGE_NAMES[1]).size(12))
                .padding([5, 10])
                .style(look::pill(self.lang == Language::En))
                .on_press(Message::SetLanguage(Language::En)),
            button(text(strings::LANGUAGE_NAMES[2]).size(12))
                .padding([5, 10])
                .style(look::pill(self.lang == Language::Ko))
                .on_press(Message::SetLanguage(Language::Ko)),
        ]
        .spacing(6);

        let nav_btn = match self.screen {
            Screen::Main => button(text(self.tr(strings::SETTINGS_TEXT)).size(13))
                .padding([6, 12])
                .style(look::secondary)
                .on_press(Message::OpenSettings),
            Screen::Settings => button(text(self.tr(strings::BACK_TEXT)).size(13))
                .padding([6, 12])
                .style(look::secondary)
                .on_press(Message::BackToMain),
        };

        row![
            image(look::server_icon_handle()).width(36).height(36),
            column![
                text(self.tr(strings::TITLE))
                    .size(20)
                    .font(look::BOLD)
                    .color(iced::Color::WHITE),
                text(self.tr(strings::SUBTITLE)).size(12).color(look::MUTED),
            ]
            .spacing(1),
            Space::new().width(Length::Fill),
            lang_row,
            nav_btn,
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    }

    fn view_main(&self) -> Element<'_, Message> {
        let (dot_color, status_title, status_detail) = self.status_summary();
        let is_running = self.running.is_some();
        let is_stopping = self.running.as_ref().is_some_and(|r| r.stopping);
        let is_online = self.status.ready;

        // 1. Status Card
        let mut status_top = row![
            container(Space::new().width(11).height(11)).style(look::dot(dot_color)),
            text(status_title)
                .size(16)
                .font(look::BOLD)
                .color(iced::Color::WHITE),
            Space::new().width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if self.preferences.unlock_all {
            status_top = status_top.push(
                container(
                    text(self.tr(strings::UNLOCK_ALL_BADGE))
                        .size(11)
                        .font(look::BOLD)
                        .color(look::GREEN),
                )
                .padding([3, 10])
                .style(look::badge(look::GREEN)),
            );
        }

        let mut status_col = column![status_top].spacing(4);
        if !status_detail.is_empty() {
            status_col = status_col.push(text(status_detail).size(13).color(look::MUTED));
        }
        let status_card = container(status_col)
            .padding([12, 14])
            .width(Length::Fill)
            .style(look::inset);

        // 2. Server Name Input
        let mut name_input = text_input(self.tr(strings::NAME_PLACEHOLDER), &self.server_name)
            .padding([9, 12])
            .size(14)
            .style(look::input);
        if !is_running {
            name_input = name_input.on_input(Message::NameChanged);
        }
        let name_block = column![
            text(self.tr(strings::NAME))
                .size(12)
                .font(look::BOLD)
                .color(look::MUTED),
            name_input,
        ]
        .spacing(6);

        // 3. Invite Code Card
        let invite_label = if self.show_full_invite {
            self.tr(strings::INVITE_OFFLINE_LABEL)
        } else {
            self.tr(strings::INVITE)
        };
        let invite_text = self.active_invite();
        let has_invite = !invite_text.is_empty();
        let copy_label = if self.copied_until.is_some() {
            self.tr(strings::COPIED)
        } else {
            self.tr(strings::COPY_TEXT)
        };
        let mut copy_btn = button(text(copy_label).size(13).font(look::BOLD))
            .padding([8, 14])
            .style(look::secondary);
        if has_invite {
            copy_btn = copy_btn.on_press(Message::CopyInvite);
        }
        let is_long_invite = self.show_full_invite || invite_text.len() > 36;
        let invite_display = if has_invite {
            text(invite_text)
                .size(if is_long_invite { 12 } else { 15 })
                .font(look::MONO)
                .color(iced::Color::WHITE)
                .wrapping(text::Wrapping::Glyph)
                .width(Length::Fill)
        } else {
            text(self.tr(strings::INVITE_EMPTY))
                .size(13)
                .color(look::GRAY)
                .width(Length::Fill)
        };
        let invite_card = if is_long_invite {
            container(
                column![
                    row![
                        text(invite_label)
                            .size(12)
                            .font(look::BOLD)
                            .color(look::MUTED)
                            .width(Length::Fill),
                        copy_btn,
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    container(invite_display).width(Length::Fill).clip(true),
                ]
                .spacing(6),
            )
            .padding([12, 14])
            .width(Length::Fill)
            .style(look::inset)
        } else {
            container(
                column![
                    text(invite_label)
                        .size(12)
                        .font(look::BOLD)
                        .color(look::MUTED),
                    row![
                        container(invite_display).width(Length::Fill).clip(true),
                        copy_btn,
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                ]
                .spacing(6),
            )
            .padding([12, 14])
            .width(Length::Fill)
            .style(look::inset)
        };

        // 4. Primary Action Row (Run/Stop, GM Admin, Back up, Open log)
        let mut primary_btn = button(
            text(self.tr(if is_running {
                strings::STOP
            } else {
                strings::RUN
            }))
            .size(14)
            .font(look::BOLD),
        )
        .padding([10, 22])
        .style(if is_running {
            look::danger
        } else {
            look::primary
        });
        if !is_stopping {
            primary_btn = primary_btn.on_press(Message::ToggleRun);
        }

        let mut admin_btn = button(text(self.tr(strings::ADMIN_TEXT)).size(13).font(look::BOLD))
            .padding([10, 14])
            .style(look::secondary);
        if is_online {
            admin_btn = admin_btn.on_press(Message::OpenAdmin);
        }

        let mut backup_btn = button(text(self.tr(strings::BACKUP_TEXT)).size(13))
            .padding([10, 14])
            .style(look::secondary);
        if !is_stopping && self.offline_backup.is_none() {
            backup_btn = backup_btn.on_press(Message::BackupNow);
        }

        let log_btn = button(text(self.tr(strings::LOG_TEXT)).size(13))
            .padding([10, 14])
            .style(look::secondary)
            .on_press(Message::OpenLog);

        let action_row = row![primary_btn, admin_btn, backup_btn, log_btn]
            .spacing(10)
            .align_y(Alignment::Center);

        // 5. Status / Notice / Error Message Box
        let msg_color = if !self.error.is_empty() {
            look::CORAL
        } else if !self.notice.is_empty() {
            look::GREEN
        } else {
            look::MUTED
        };
        let msg_card = container(
            column![
                row![
                    container(text(self.status_box_text()).size(12.5).color(msg_color))
                        .width(Length::Fill),
                    button(text(self.tr(strings::COPY_MSG)).size(11))
                        .padding([5, 10])
                        .style(look::secondary)
                        .on_press(Message::CopyStatusText),
                ]
                .spacing(10)
                .align_y(Alignment::Start),
            ]
            .spacing(4),
        )
        .padding([12, 14])
        .width(Length::Fill)
        .style(look::inset);

        column![status_card, name_block, invite_card, action_row, msg_card]
            .spacing(12)
            .into()
    }

    fn view_settings(&self) -> Element<'_, Message> {
        // 1. Unlock All Toggle
        let unlock_card = container(
            column![
                checkbox(self.preferences.unlock_all)
                    .label(self.tr(strings::UNLOCK_ALL_LABEL))
                    .on_toggle(Message::ToggleUnlockAll)
                    .text_size(14)
                    .style(look::check),
                text(self.tr(strings::UNLOCK_ALL_HINT))
                    .size(12)
                    .color(look::MUTED),
            ]
            .spacing(6),
        )
        .padding([12, 14])
        .width(Length::Fill)
        .style(look::inset);

        // 2. Offline Full S1 Invite Controls
        let has_full = !self.current_full_invite().is_empty();
        let copy_full_label = if self.copied_full_until.is_some() {
            self.tr(strings::COPIED)
        } else {
            self.tr(strings::COPY_FULL_INVITE)
        };
        let mut copy_full_btn = button(text(copy_full_label).size(13))
            .padding([8, 14])
            .style(look::secondary);
        if has_full {
            copy_full_btn = copy_full_btn.on_press(Message::CopyFullInvite);
        }
        let invite_opts_card = container(
            column![
                checkbox(self.show_full_invite)
                    .label(self.tr(strings::SHOW_FULL_INVITE))
                    .on_toggle(Message::ToggleShowFullInvite)
                    .text_size(13)
                    .style(look::check),
                row![copy_full_btn].spacing(8),
            ]
            .spacing(8),
        )
        .padding([12, 14])
        .width(Length::Fill)
        .style(look::inset);

        // 3. Backup Folder & Data Dir
        let folder_card = container(
            column![
                text(self.tr(strings::BACKUP_FOLDER_LABEL))
                    .size(12)
                    .font(look::BOLD)
                    .color(look::MUTED),
                row![
                    text_input(
                        self.tr(strings::BACKUP_FOLDER_PLACEHOLDER),
                        &self.backup_folder_input
                    )
                    .on_input(Message::BackupFolderInputChanged)
                    .padding([8, 10])
                    .size(13)
                    .style(look::input),
                    button(text(self.tr(strings::SAVE_FOLDER)).size(12))
                        .padding([8, 12])
                        .style(look::primary)
                        .on_press(Message::SaveBackupFolder),
                    button(text(self.tr(strings::CLEAR_FOLDER)).size(12))
                        .padding([8, 10])
                        .style(look::secondary)
                        .on_press(Message::ClearBackupFolder),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                row![
                    text(format!(
                        "{} {}",
                        self.tr(strings::DATA_DIR_LABEL),
                        self.state.display()
                    ))
                    .size(11.5)
                    .color(look::MUTED)
                    .width(Length::Fill),
                    button(text(self.tr(strings::OPEN_DATA)).size(12))
                        .padding([7, 12])
                        .style(look::secondary)
                        .on_press(Message::OpenDataFolder),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(8),
        )
        .padding([12, 14])
        .width(Length::Fill)
        .style(look::inset);

        // 4. Invite Rotation (only when running)
        let is_online = self.status.ready;
        let rotate_body: Element<'_, Message> = if self.confirm_rotate {
            column![
                text(self.tr(strings::ROTATE_CONFIRM_MSG))
                    .size(12.5)
                    .color(look::CORAL),
                row![
                    button(text(self.tr(strings::CONFIRM)).size(13).font(look::BOLD))
                        .padding([8, 14])
                        .style(look::danger)
                        .on_press(Message::ConfirmRotate),
                    button(text(self.tr(strings::CANCEL)).size(13))
                        .padding([8, 14])
                        .style(look::secondary)
                        .on_press(Message::CancelRotate),
                ]
                .spacing(8),
            ]
            .spacing(8)
            .into()
        } else {
            let mut rotate_btn = button(text(self.tr(strings::ROTATE_INVITE)).size(13))
                .padding([8, 14])
                .style(look::danger);
            if is_online {
                rotate_btn = rotate_btn.on_press(Message::RequestRotate);
            }
            row![rotate_btn].into()
        };
        let rotate_card = container(rotate_body)
            .padding([12, 14])
            .width(Length::Fill)
            .style(look::inset);

        let mut col = column![unlock_card, invite_opts_card, folder_card, rotate_card].spacing(10);
        if !self.error.is_empty() || !self.notice.is_empty() {
            let (msg, color) = if !self.error.is_empty() {
                (self.error.as_str(), look::CORAL)
            } else {
                (self.notice.as_str(), look::GREEN)
            };
            col = col.push(
                container(text(msg).size(12).color(color))
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(look::inset),
            );
        }
        scrollable(col).into()
    }

    fn view_close_confirm(&self) -> Element<'_, Message> {
        let dialog = container(
            column![
                text(self.tr(strings::CLOSE_WARN_TITLE))
                    .size(17)
                    .font(look::BOLD)
                    .color(iced::Color::WHITE),
                text(self.tr(strings::CLOSE_WARN_BODY))
                    .size(13.5)
                    .color(look::MUTED),
                row![
                    button(
                        text(self.tr(strings::HIDE_TO_TRAY))
                            .size(13)
                            .font(look::BOLD)
                    )
                    .padding([9, 14])
                    .style(look::primary)
                    .on_press(Message::HideToTray),
                    button(
                        text(self.tr(strings::STOP_AND_EXIT))
                            .size(13)
                            .font(look::BOLD)
                    )
                    .padding([9, 14])
                    .style(look::danger)
                    .on_press(Message::ConfirmCloseStop),
                    button(text(self.tr(strings::CANCEL)).size(13))
                        .padding([9, 14])
                        .style(look::secondary)
                        .on_press(Message::CancelClose),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(14),
        )
        .padding(20)
        .max_width(540.0)
        .style(look::modal);

        container(dialog)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(look::scrim)
            .into()
    }

    fn view(&self) -> Element<'_, Message> {
        let body = match self.screen {
            Screen::Main => self.view_main(),
            Screen::Settings => self.view_settings(),
        };
        let card = container(column![self.header(), body].spacing(14))
            .padding(18)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(look::panel);
        let base = container(card)
            .padding(14)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(look::backdrop);
        if self.confirm_close {
            stack![base, self.view_close_confirm()]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            base.into()
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![window::close_requests().map(|_| Message::CloseRequested)];
        if self.running.is_some()
            || self.offline_backup.is_some()
            || self.copied_until.is_some()
            || self.copied_full_until.is_some()
            || self.tray.is_some()
        {
            let ms = if self.running.is_some() || self.offline_backup.is_some() {
                180
            } else {
                250
            };
            subs.push(iced::time::every(Duration::from_millis(ms)).map(|_| Message::Tick));
        }
        Subscription::batch(subs)
    }
}

fn view_window(app: &ServerGuiApp, _: window::Id) -> Element<'_, Message> {
    app.view()
}

fn main() -> iced::Result {
    iced::daemon(ServerGuiApp::boot, ServerGuiApp::update, view_window)
        .title(|app: &ServerGuiApp, _| app.title())
        .theme(|_: &ServerGuiApp, _| Theme::Dark)
        .style(|app: &ServerGuiApp, theme: &Theme| look::surface(theme, app.paint))
        .subscription(ServerGuiApp::subscription)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_parsing_and_trilingual_copy_are_complete() {
        assert_eq!(Language::from_code("vi_VN.UTF-8"), Some(Language::Vi));
        assert_eq!(Language::from_code("en_US.UTF-8"), Some(Language::En));
        assert_eq!(Language::from_code("ko_KR.UTF-8"), Some(Language::Ko));
        assert_eq!(Language::from_code("fr_FR.UTF-8"), None);
        for lang in [Language::Vi, Language::En, Language::Ko] {
            assert!(!lang.tr(strings::RUNNING).is_empty());
            assert!(!lang.tr(strings::ADMIN_TEXT).is_empty());
            assert!(!lang.tr(strings::UNLOCK_ALL_LABEL).is_empty());
            assert!(!lang.tr(strings::COPY_FULL_INVITE).is_empty());
            assert!(!lang.tr(strings::ROTATE_INVITE).is_empty());
            assert!(!lang.tr(strings::CLOSE_WARN_TITLE).is_empty());
            assert!(!lang.tr(strings::CLOSE_WARN_BODY).is_empty());
            assert!(!lang.tr(strings::HIDE_TO_TRAY).is_empty());
            assert!(!lang.tr(strings::STOP_AND_EXIT).is_empty());
            assert!(!lang.tr(strings::TRAY_OPEN).is_empty());
            assert!(!lang.tr(strings::TRAY_QUIT).is_empty());
        }
    }

    #[test]
    fn bundle_root_discovery_supports_root_and_bin_layouts() {
        let base = std::env::temp_dir().join(format!("kr-server-gui-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("bin")).unwrap();
        fs::write(base.join("manifest.json"), b"{}").unwrap();
        fs::write(base.join("kr-package.py"), b"#").unwrap();

        let root_exe = base.join("BoomServer");
        let bin_exe = base.join("bin").join("boom-server-gui");
        assert_eq!(discover_bundle_root(&root_exe), Some(base.clone()));
        assert_eq!(discover_bundle_root(&bin_exe), Some(base.clone()));
        let _ = fs::remove_dir_all(&base);
    }
}
