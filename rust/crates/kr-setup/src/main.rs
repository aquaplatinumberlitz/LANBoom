//! LANBoom Setup GUI installer (`iced` + per-user HKCU shortcuts/uninstall, zero UAC, zero cmd).
#![deny(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod engine;
mod look;
mod platform;
mod strings;

use engine::{
    InstallOutcome, InstallPlan, Phase, Progress, SetupError, UninstallOutcome,
    discover_source_root, install_blocking, server_payload_ready, trigger_deferred_self_delete,
    uninstall_client, uninstall_server,
};
use iced::{
    Alignment, Element, Length, Size, Subscription, Task, Theme,
    widget::{
        Space, button, checkbox, column, container, image, progress_bar, row, text, text_input,
    },
    window,
};
use std::{
    env,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use strings::{CopyKey, Language};

const INSTALL_SIZE: Size = Size::new(620.0, 520.0);
const UNINSTALL_SIZE: Size = Size::new(580.0, 380.0);

#[derive(Clone, Debug)]
enum CliAction {
    GuiInstall,
    GuiUninstallClient,
    GuiUninstallServer,
    SilentInstall {
        source: Option<PathBuf>,
        client_dir: PathBuf,
        with_server: bool,
        server_dir: PathBuf,
        desktop: bool,
        start_menu: bool,
    },
    SilentUninstallClient {
        client_dir: PathBuf,
    },
    SilentUninstallServer {
        server_dir: PathBuf,
        purge_data: bool,
    },
}

fn parse_cli() -> Result<CliAction, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let value_of = |flag: &str| -> Result<Option<PathBuf>, String> {
        let mut iter = args.iter();
        while let Some(arg) = iter.next() {
            if arg == flag {
                let v = iter
                    .next()
                    .ok_or_else(|| format!("missing value for {flag}"))?;
                return Ok(Some(PathBuf::from(v)));
            }
        }
        Ok(None)
    };

    if has("--install-silent") {
        let client_dir = value_of("--client-dir")?.unwrap_or_else(platform::default_client_dir);
        let server_dir = value_of("--server-dir")?.unwrap_or_else(platform::default_server_dir);
        let source = value_of("--source")?;
        return Ok(CliAction::SilentInstall {
            source,
            client_dir,
            with_server: has("--with-server"),
            server_dir,
            desktop: !has("--no-desktop"),
            start_menu: !has("--no-start-menu"),
        });
    }
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    if has("--uninstall-server") {
        let server_dir = value_of("--server-dir")?.unwrap_or_else(|| {
            detect_installed_dir(
                exe_dir.as_deref(),
                engine::SERVER_RECEIPT,
                platform::default_server_dir(),
            )
        });
        if has("--silent") {
            return Ok(CliAction::SilentUninstallServer {
                server_dir,
                purge_data: has("--purge-data"),
            });
        }
        return Ok(CliAction::GuiUninstallServer);
    }
    if has("--uninstall") {
        let client_dir = value_of("--client-dir")?.unwrap_or_else(|| {
            detect_installed_dir(
                exe_dir.as_deref(),
                engine::CLIENT_RECEIPT,
                platform::default_client_dir(),
            )
        });
        if has("--silent") {
            return Ok(CliAction::SilentUninstallClient { client_dir });
        }
        return Ok(CliAction::GuiUninstallClient);
    }
    Ok(CliAction::GuiInstall)
}

fn detect_installed_dir(exe_dir: Option<&Path>, receipt: &str, fallback: PathBuf) -> PathBuf {
    if let Some(dir) = exe_dir
        && dir.join(receipt).is_file()
    {
        return engine::read_receipt_install_dir(&dir.join(receipt))
            .unwrap_or_else(|| dir.to_path_buf());
    }
    if fallback.join(receipt).is_file() {
        return engine::read_receipt_install_dir(&fallback.join(receipt)).unwrap_or(fallback);
    }
    if receipt == engine::SERVER_RECEIPT {
        let helper = engine::server_uninstaller_dir(&fallback).join(receipt);
        if helper.is_file() {
            return engine::read_receipt_install_dir(&helper).unwrap_or(fallback);
        }
    }
    exe_dir.map_or(fallback, Path::to_path_buf)
}

#[derive(Clone, Debug)]
enum Mode {
    MissingPayload,
    InstallOptions,
    Installing(Progress),
    InstallDone(InstallOutcome),
    InstallError(String),
    UninstallClientConfirm,
    UninstallServerConfirm { keep_state: bool },
    Uninstalling,
    UninstallDone(UninstallOutcome),
    UninstallError(String),
}

#[derive(Clone, Debug)]
enum Message {
    Language(Language),
    ClientDirChanged(String),
    BrowseClientDir,
    ClientDirPicked(Option<PathBuf>),
    DesktopShortcut(bool),
    StartMenuShortcut(bool),
    ServerOption(bool),
    ServerDirChanged(String),
    BrowseServerDir,
    ServerDirPicked(Option<PathBuf>),
    StartInstall,
    KeepServerState(bool),
    StartUninstall,
    Tick,
    PlayNow,
    OpenServer,
    BackToOptions,
    Close,
}

type JobSlot = Arc<Mutex<Option<JobState>>>;

enum JobState {
    Progress(Progress),
    InstallDone(Result<InstallOutcome, SetupError>),
    UninstallDone(Result<UninstallOutcome, SetupError>),
}

struct SetupApp {
    language: Language,
    mode: Mode,
    self_exe: PathBuf,
    source_root: Option<PathBuf>,
    has_server_payload: bool,
    client_dir: String,
    server_dir: String,
    desktop_shortcut: bool,
    start_menu_shortcut: bool,
    install_server: bool,
    uninstall_server_mode: bool,
    deferred_cleanup: Option<UninstallOutcome>,
    job: JobSlot,
    paint: u8,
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

fn copy_text(lang: Language, err: &SetupError) -> String {
    match err {
        SetupError::EmptyPath => lang.get(CopyKey::ErrEmptyPath).to_owned(),
        SetupError::SameOrNestedDirs => lang.get(CopyKey::ErrSameDir).to_owned(),
        SetupError::AppRunning => lang.get(CopyKey::ErrAppRunning).to_owned(),
        SetupError::MissingPayload(d) => format!("{}: {d}", lang.get(CopyKey::MissingPayloadBody)),
        SetupError::VerifyFailed(d) => d.clone(),
        SetupError::Io(d) => d.clone(),
    }
}

impl SetupApp {
    fn boot(kind: UiLaunch) -> (Self, Task<Message>) {
        let self_exe = env::current_exe().unwrap_or_else(|_| PathBuf::from(engine::SETUP_EXE_NAME));
        let source_root = discover_source_root(&self_exe);
        let has_server_payload = source_root.as_deref().is_some_and(server_payload_ready);

        let exe_dir = self_exe.parent().map(Path::to_path_buf);

        let (mode, size, uninstall_server_mode, client_dir, server_dir) = match kind {
            UiLaunch::Install => {
                let m = if source_root.is_some() {
                    Mode::InstallOptions
                } else {
                    Mode::MissingPayload
                };
                (
                    m,
                    INSTALL_SIZE,
                    false,
                    platform::default_client_dir()
                        .to_string_lossy()
                        .into_owned(),
                    platform::default_server_dir()
                        .to_string_lossy()
                        .into_owned(),
                )
            }
            UiLaunch::UninstallClient => (
                Mode::UninstallClientConfirm,
                UNINSTALL_SIZE,
                false,
                detect_installed_dir(
                    exe_dir.as_deref(),
                    engine::CLIENT_RECEIPT,
                    platform::default_client_dir(),
                )
                .to_string_lossy()
                .into_owned(),
                platform::default_server_dir()
                    .to_string_lossy()
                    .into_owned(),
            ),
            UiLaunch::UninstallServer => (
                Mode::UninstallServerConfirm { keep_state: true },
                UNINSTALL_SIZE,
                true,
                platform::default_client_dir()
                    .to_string_lossy()
                    .into_owned(),
                detect_installed_dir(
                    exe_dir.as_deref(),
                    engine::SERVER_RECEIPT,
                    platform::default_server_dir(),
                )
                .to_string_lossy()
                .into_owned(),
            ),
        };

        let (_id, opened) = window::open(window::Settings {
            size,
            min_size: Some(size),
            resizable: false,
            position: window::Position::Centered,
            exit_on_close_request: false,
            icon: look::window_icon(),
            platform_specific: window_platform_settings(),
            ..Default::default()
        });

        let app = Self {
            language: Language::Vi,
            mode,
            self_exe,
            source_root,
            has_server_payload,
            client_dir,
            server_dir,
            desktop_shortcut: true,
            start_menu_shortcut: true,
            install_server: false,
            uninstall_server_mode,
            deferred_cleanup: None,
            job: Arc::new(Mutex::new(None)),
            paint: 0,
        };
        (app, opened.discard())
    }

    fn t(&self, key: CopyKey) -> &'static str {
        self.language.get(key)
    }

    fn title(&self) -> String {
        match self.mode {
            Mode::UninstallClientConfirm
            | Mode::UninstallServerConfirm { .. }
            | Mode::Uninstalling
            | Mode::UninstallDone(_)
            | Mode::UninstallError(_) => {
                if self.uninstall_server_mode {
                    self.t(CopyKey::UninstallServerTitle).to_owned()
                } else {
                    self.t(CopyKey::UninstallTitle).to_owned()
                }
            }
            _ => self.t(CopyKey::Title).to_owned(),
        }
    }

    fn exit_with_cleanup(&mut self) -> Task<Message> {
        if let Some(outcome) = self.deferred_cleanup.take() {
            trigger_deferred_self_delete(&outcome);
        }
        iced::exit()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        self.paint = self.paint.wrapping_add(1);
        match message {
            Message::Language(lang) => self.language = lang,
            Message::ClientDirChanged(val) => self.client_dir = val,
            Message::BrowseClientDir => {
                let initial = PathBuf::from(self.client_dir.trim());
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || platform::pick_folder(&initial))
                            .await
                            .ok()
                            .flatten()
                    },
                    Message::ClientDirPicked,
                );
            }
            Message::ClientDirPicked(Some(path)) => {
                self.client_dir = path.to_string_lossy().into_owned();
            }
            Message::ClientDirPicked(None) => {}
            Message::DesktopShortcut(v) => self.desktop_shortcut = v,
            Message::StartMenuShortcut(v) => self.start_menu_shortcut = v,
            Message::ServerOption(v) => self.install_server = v,
            Message::ServerDirChanged(val) => self.server_dir = val,
            Message::BrowseServerDir => {
                let initial = PathBuf::from(self.server_dir.trim());
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || platform::pick_folder(&initial))
                            .await
                            .ok()
                            .flatten()
                    },
                    Message::ServerDirPicked,
                );
            }
            Message::ServerDirPicked(Some(path)) => {
                self.server_dir = path.to_string_lossy().into_owned();
            }
            Message::ServerDirPicked(None) => {}
            Message::StartInstall => {
                let Some(source_root) = self.source_root.clone() else {
                    self.mode = Mode::MissingPayload;
                    return Task::none();
                };
                let plan = InstallPlan {
                    source_root,
                    self_exe: self.self_exe.clone(),
                    client_dir: PathBuf::from(self.client_dir.trim()),
                    install_server: self.install_server && self.has_server_payload,
                    server_dir: PathBuf::from(self.server_dir.trim()),
                    desktop_shortcut: self.desktop_shortcut,
                    start_menu_shortcut: self.start_menu_shortcut,
                    write_os_integration: true,
                };
                self.mode = Mode::Installing(Progress {
                    phase: Phase::CopyClient,
                    fraction: 0.02,
                    done_files: 0,
                    total_files: 1,
                    detail: String::new(),
                });
                let slot = Arc::clone(&self.job);
                thread::spawn(move || {
                    let result = install_blocking(&plan, |p| {
                        if let Ok(mut guard) = slot.lock() {
                            *guard = Some(JobState::Progress(p));
                        }
                    });
                    if let Ok(mut guard) = slot.lock() {
                        *guard = Some(JobState::InstallDone(result));
                    }
                });
            }
            Message::KeepServerState(v) => {
                if let Mode::UninstallServerConfirm { ref mut keep_state } = self.mode {
                    *keep_state = v;
                }
            }
            Message::StartUninstall => {
                let keep_state = match self.mode {
                    Mode::UninstallServerConfirm { keep_state } => keep_state,
                    _ => true,
                };
                let server_mode = self.uninstall_server_mode;
                let target = if server_mode {
                    PathBuf::from(self.server_dir.trim())
                } else {
                    PathBuf::from(self.client_dir.trim())
                };
                let self_exe = self.self_exe.clone();
                self.mode = Mode::Uninstalling;
                let slot = Arc::clone(&self.job);
                thread::spawn(move || {
                    let res = if server_mode {
                        uninstall_server(&target, &self_exe, keep_state, true)
                    } else {
                        uninstall_client(&target, &self_exe, true)
                    };
                    if let Ok(mut guard) = slot.lock() {
                        *guard = Some(JobState::UninstallDone(res));
                    }
                });
            }
            Message::Tick => {
                let next = self.job.lock().ok().and_then(|mut g| g.take());
                match next {
                    Some(JobState::Progress(p)) => {
                        if matches!(self.mode, Mode::Installing(_)) {
                            self.mode = Mode::Installing(p);
                        }
                    }
                    Some(JobState::InstallDone(Ok(out))) => {
                        self.mode = Mode::InstallDone(out);
                    }
                    Some(JobState::InstallDone(Err(err))) => {
                        self.mode = Mode::InstallError(copy_text(self.language, &err));
                    }
                    Some(JobState::UninstallDone(Ok(out))) => {
                        self.deferred_cleanup = Some(out.clone());
                        self.mode = Mode::UninstallDone(out);
                    }
                    Some(JobState::UninstallDone(Err(err))) => {
                        self.mode = Mode::UninstallError(copy_text(self.language, &err));
                    }
                    None => {}
                }
            }
            Message::PlayNow => {
                if let Mode::InstallDone(ref out) = self.mode {
                    let _ = platform::launch_detached(&out.client_exe);
                }
                return self.exit_with_cleanup();
            }
            Message::OpenServer => {
                if let Mode::InstallDone(ref out) = self.mode
                    && let Some(ref srv) = out.server_exe
                {
                    let _ = platform::launch_detached(srv);
                }
                return self.exit_with_cleanup();
            }
            Message::BackToOptions => {
                self.mode = Mode::InstallOptions;
            }
            Message::Close => {
                if !matches!(self.mode, Mode::Installing(_) | Mode::Uninstalling) {
                    return self.exit_with_cleanup();
                }
            }
        }
        Task::none()
    }

    fn header(&self) -> Element<'_, Message> {
        let icon = if self.uninstall_server_mode {
            look::server_logo()
        } else {
            look::client_logo()
        };
        let title_str = if matches!(
            self.mode,
            Mode::UninstallClientConfirm
                | Mode::UninstallServerConfirm { .. }
                | Mode::Uninstalling
                | Mode::UninstallDone(_)
                | Mode::UninstallError(_)
        ) {
            if self.uninstall_server_mode {
                self.t(CopyKey::UninstallServerTitle)
            } else {
                self.t(CopyKey::UninstallTitle)
            }
        } else {
            self.t(CopyKey::Title)
        };

        let lang_row = row(Language::ALL.iter().map(|&lang| {
            button(text(lang.label()).size(12))
                .padding([5, 9])
                .style(look::segment(self.language == lang))
                .on_press(Message::Language(lang))
                .into()
        }))
        .spacing(6);

        row![
            image(icon).width(44).height(44),
            column![
                text(title_str)
                    .size(20)
                    .font(look::BOLD)
                    .color(iced::Color::WHITE),
                text(self.t(CopyKey::Subtitle)).size(12).color(look::MUTED),
            ]
            .spacing(2)
            .width(Length::Fill),
            lang_row,
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    }

    fn view(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = match &self.mode {
            Mode::MissingPayload => column![
                text(self.t(CopyKey::MissingPayloadTitle))
                    .size(18)
                    .font(look::BOLD)
                    .color(look::CORAL),
                text(self.t(CopyKey::MissingPayloadBody))
                    .size(14)
                    .color(iced::Color::WHITE),
                Space::new().height(Length::Fill),
                row![
                    Space::new().width(Length::Fill),
                    button(text(self.t(CopyKey::CloseBtn)).size(14))
                        .padding([9, 18])
                        .style(look::primary)
                        .on_press(Message::Close),
                ]
            ]
            .spacing(14)
            .into(),

            Mode::InstallOptions => {
                let mut col = column![
                    text(self.t(CopyKey::ClientDirLabel))
                        .size(13)
                        .font(look::BOLD)
                        .color(look::MUTED),
                    row![
                        text_input("", &self.client_dir)
                            .on_input(Message::ClientDirChanged)
                            .padding(9)
                            .size(13)
                            .style(look::field)
                            .width(Length::Fill),
                        button(text(self.t(CopyKey::Browse)).size(13))
                            .padding([9, 14])
                            .style(look::secondary)
                            .on_press(Message::BrowseClientDir),
                    ]
                    .spacing(8),
                    row![
                        checkbox(self.desktop_shortcut)
                            .label(self.t(CopyKey::DesktopShortcut))
                            .on_toggle(Message::DesktopShortcut)
                            .style(look::check)
                            .size(18)
                            .text_size(13),
                        checkbox(self.start_menu_shortcut)
                            .label(self.t(CopyKey::StartMenuShortcut))
                            .on_toggle(Message::StartMenuShortcut)
                            .style(look::check)
                            .size(18)
                            .text_size(13),
                    ]
                    .spacing(18),
                ]
                .spacing(10);

                if self.has_server_payload {
                    let mut srv_box = column![
                        row![
                            image(look::server_logo()).width(24).height(24),
                            checkbox(self.install_server)
                                .label(self.t(CopyKey::ServerOption))
                                .on_toggle(Message::ServerOption)
                                .style(look::check)
                                .size(18)
                                .text_size(13),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(self.t(CopyKey::ServerHint))
                            .size(12)
                            .color(look::MUTED),
                    ]
                    .spacing(8);

                    if self.install_server {
                        srv_box = srv_box
                            .push(
                                text(self.t(CopyKey::ServerDirLabel))
                                    .size(12)
                                    .font(look::BOLD)
                                    .color(look::MUTED),
                            )
                            .push(
                                row![
                                    text_input("", &self.server_dir)
                                        .on_input(Message::ServerDirChanged)
                                        .padding(8)
                                        .size(13)
                                        .style(look::field)
                                        .width(Length::Fill),
                                    button(text(self.t(CopyKey::Browse)).size(13))
                                        .padding([8, 14])
                                        .style(look::secondary)
                                        .on_press(Message::BrowseServerDir),
                                ]
                                .spacing(8),
                            );
                    }
                    col = col.push(container(srv_box).padding(12).style(look::inset));
                }

                col = col.push(Space::new().height(Length::Fill)).push(
                    row![
                        Space::new().width(Length::Fill),
                        button(text(self.t(CopyKey::CancelBtn)).size(14))
                            .padding([10, 18])
                            .style(look::secondary)
                            .on_press(Message::Close),
                        button(text(self.t(CopyKey::InstallBtn)).size(14).font(look::BOLD))
                            .padding([10, 24])
                            .style(look::primary)
                            .on_press(Message::StartInstall),
                    ]
                    .spacing(10),
                );
                col.into()
            }

            Mode::Installing(p) => {
                let pct = (p.fraction * 100.0).round() as u32;
                column![
                    text(self.t(CopyKey::InstallingTitle))
                        .size(16)
                        .font(look::BOLD)
                        .color(iced::Color::WHITE),
                    text(self.t(p.phase.copy_key())).size(13).color(look::MUTED),
                    progress_bar(0.0..=1.0, p.fraction)
                        .girth(16)
                        .style(look::bar),
                    row![
                        text(format!("{} / {}  ({pct}%)", p.done_files, p.total_files))
                            .size(12)
                            .color(look::MINT),
                        Space::new().width(Length::Fill),
                    ],
                    text(&p.detail).size(12).color(look::MUTED),
                    Space::new().height(Length::Fill),
                ]
                .spacing(12)
                .into()
            }

            Mode::InstallDone(out) => {
                let mut summary = column![
                    text(self.t(CopyKey::DoneTitle))
                        .size(18)
                        .font(look::BOLD)
                        .color(look::MINT),
                    text(self.t(CopyKey::DoneClientLine))
                        .size(12)
                        .color(look::MUTED),
                    text(out.client_dir.to_string_lossy().into_owned())
                        .size(13)
                        .color(iced::Color::WHITE),
                ]
                .spacing(6);

                if let Some(ref srv_dir) = out.server_dir {
                    summary = summary
                        .push(
                            text(self.t(CopyKey::DoneServerLine))
                                .size(12)
                                .color(look::MUTED),
                        )
                        .push(
                            text(srv_dir.to_string_lossy().into_owned())
                                .size(13)
                                .color(iced::Color::WHITE),
                        );
                }

                summary = summary.push(
                    text(format!(
                        "{} ({})",
                        self.t(CopyKey::DoneVerifiedLine),
                        out.client_verified_files + out.server_verified_files
                    ))
                    .size(13)
                    .color(look::MINT),
                );

                let mut actions = row![Space::new().width(Length::Fill)].spacing(10);
                if out.server_exe.is_some() {
                    actions = actions.push(
                        button(text(self.t(CopyKey::OpenServerBtn)).size(14))
                            .padding([10, 16])
                            .style(look::secondary)
                            .on_press(Message::OpenServer),
                    );
                }
                actions = actions
                    .push(
                        button(text(self.t(CopyKey::CloseBtn)).size(14))
                            .padding([10, 16])
                            .style(look::secondary)
                            .on_press(Message::Close),
                    )
                    .push(
                        button(text(self.t(CopyKey::PlayNowBtn)).size(14).font(look::BOLD))
                            .padding([10, 22])
                            .style(look::primary)
                            .on_press(Message::PlayNow),
                    );

                column![
                    container(summary).padding(14).style(look::inset),
                    Space::new().height(Length::Fill),
                    actions,
                ]
                .spacing(12)
                .into()
            }

            Mode::InstallError(err) => column![
                text(self.t(CopyKey::ErrorTitle))
                    .size(17)
                    .font(look::BOLD)
                    .color(look::CORAL),
                container(text(err).size(13).color(iced::Color::WHITE))
                    .padding(12)
                    .style(look::inset),
                Space::new().height(Length::Fill),
                row![
                    Space::new().width(Length::Fill),
                    button(text(self.t(CopyKey::BackBtn)).size(14))
                        .padding([9, 16])
                        .style(look::secondary)
                        .on_press(Message::BackToOptions),
                    button(text(self.t(CopyKey::CloseBtn)).size(14))
                        .padding([9, 16])
                        .style(look::primary)
                        .on_press(Message::Close),
                ]
                .spacing(10),
            ]
            .spacing(12)
            .into(),

            Mode::UninstallClientConfirm => column![
                container(
                    column![
                        text(&self.client_dir)
                            .size(13)
                            .font(look::BOLD)
                            .color(iced::Color::WHITE),
                        text(self.t(CopyKey::UninstallClientWarn))
                            .size(13)
                            .color(look::MUTED),
                    ]
                    .spacing(8)
                )
                .padding(12)
                .style(look::inset),
                Space::new().height(Length::Fill),
                row![
                    Space::new().width(Length::Fill),
                    button(text(self.t(CopyKey::CancelBtn)).size(14))
                        .padding([9, 18])
                        .style(look::secondary)
                        .on_press(Message::Close),
                    button(
                        text(self.t(CopyKey::UninstallBtn))
                            .size(14)
                            .font(look::BOLD)
                    )
                    .padding([9, 20])
                    .style(look::danger)
                    .on_press(Message::StartUninstall),
                ]
                .spacing(10),
            ]
            .spacing(12)
            .into(),

            Mode::UninstallServerConfirm { keep_state } => column![
                container(
                    column![
                        text(&self.server_dir)
                            .size(13)
                            .font(look::BOLD)
                            .color(iced::Color::WHITE),
                        text(self.t(CopyKey::UninstallServerWarn))
                            .size(13)
                            .color(look::MUTED),
                        checkbox(*keep_state)
                            .label(self.t(CopyKey::KeepServerState))
                            .on_toggle(Message::KeepServerState)
                            .style(look::check)
                            .size(18)
                            .text_size(13),
                    ]
                    .spacing(8)
                )
                .padding(12)
                .style(look::inset),
                Space::new().height(Length::Fill),
                row![
                    Space::new().width(Length::Fill),
                    button(text(self.t(CopyKey::CancelBtn)).size(14))
                        .padding([9, 18])
                        .style(look::secondary)
                        .on_press(Message::Close),
                    button(
                        text(self.t(CopyKey::UninstallBtn))
                            .size(14)
                            .font(look::BOLD)
                    )
                    .padding([9, 20])
                    .style(look::danger)
                    .on_press(Message::StartUninstall),
                ]
                .spacing(10),
            ]
            .spacing(12)
            .into(),

            Mode::Uninstalling => column![
                text(self.t(CopyKey::UninstallingText))
                    .size(15)
                    .font(look::BOLD)
                    .color(iced::Color::WHITE),
                progress_bar(0.0..=1.0, 0.65).girth(14).style(look::bar),
                Space::new().height(Length::Fill),
            ]
            .spacing(14)
            .into(),

            Mode::UninstallDone(out) => {
                let mut info = column![
                    text(format!(
                        "{} ({})",
                        self.t(CopyKey::UninstallDoneText),
                        out.removed_files
                    ))
                    .size(15)
                    .font(look::BOLD)
                    .color(look::MINT),
                ]
                .spacing(6);
                if out.kept_state {
                    info = info.push(
                        text(self.t(CopyKey::KeepServerState))
                            .size(12)
                            .color(look::MUTED),
                    );
                }
                column![
                    container(info).padding(14).style(look::inset),
                    Space::new().height(Length::Fill),
                    row![
                        Space::new().width(Length::Fill),
                        button(text(self.t(CopyKey::CloseBtn)).size(14).font(look::BOLD))
                            .padding([9, 22])
                            .style(look::primary)
                            .on_press(Message::Close),
                    ],
                ]
                .spacing(12)
                .into()
            }

            Mode::UninstallError(err) => column![
                text(self.t(CopyKey::ErrorTitle))
                    .size(16)
                    .font(look::BOLD)
                    .color(look::CORAL),
                container(text(err).size(13).color(iced::Color::WHITE))
                    .padding(12)
                    .style(look::inset),
                Space::new().height(Length::Fill),
                row![
                    Space::new().width(Length::Fill),
                    button(text(self.t(CopyKey::CloseBtn)).size(14))
                        .padding([9, 18])
                        .style(look::primary)
                        .on_press(Message::Close),
                ],
            ]
            .spacing(12)
            .into(),
        };

        let card = container(column![self.header(), body].spacing(16))
            .padding(20)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(look::panel);

        container(card)
            .padding(16)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(look::backdrop)
            .into()
    }
}

#[derive(Clone, Copy)]
enum UiLaunch {
    Install,
    UninstallClient,
    UninstallServer,
}

fn view_window(app: &SetupApp, _: window::Id) -> Element<'_, Message> {
    app.view()
}

fn run_gui(kind: UiLaunch) -> iced::Result {
    iced::daemon(move || SetupApp::boot(kind), SetupApp::update, view_window)
        .title(|app: &SetupApp, _| app.title())
        .theme(|_: &SetupApp, _| Theme::Dark)
        .style(|app: &SetupApp, theme: &Theme| look::surface(theme, app.paint))
        .subscription(|app| {
            let mut subs = vec![window::close_requests().map(|_| Message::Close)];
            if matches!(app.mode, Mode::Installing(_) | Mode::Uninstalling) {
                subs.push(iced::time::every(Duration::from_millis(80)).map(|_| Message::Tick));
            }
            Subscription::batch(subs)
        })
        .run()
}

fn main() -> std::process::ExitCode {
    let action = match parse_cli() {
        Ok(a) => a,
        Err(err) => {
            eprintln!("LANBoom-Setup error: {err}");
            return std::process::ExitCode::from(2);
        }
    };

    let self_exe = env::current_exe().unwrap_or_else(|_| PathBuf::from(engine::SETUP_EXE_NAME));
    match action {
        CliAction::SilentInstall {
            source,
            client_dir,
            with_server,
            server_dir,
            desktop,
            start_menu,
        } => {
            let source_root = source.or_else(|| discover_source_root(&self_exe));
            let Some(source_root) = source_root else {
                eprintln!(
                    "Missing LANBoom payload directory next to {SETUP_EXE}",
                    SETUP_EXE = engine::SETUP_EXE_NAME
                );
                return std::process::ExitCode::from(1);
            };
            let plan = InstallPlan {
                source_root,
                self_exe,
                client_dir,
                install_server: with_server,
                server_dir,
                desktop_shortcut: desktop,
                start_menu_shortcut: start_menu,
                write_os_integration: true,
            };
            if let Err(err) = install_blocking(&plan, |_| {}) {
                eprintln!("Silent install failed: {err}");
                return std::process::ExitCode::from(1);
            }
            std::process::ExitCode::SUCCESS
        }
        CliAction::SilentUninstallClient { client_dir } => {
            match uninstall_client(&client_dir, &self_exe, true) {
                Ok(out) => {
                    trigger_deferred_self_delete(&out);
                    std::process::ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("Silent uninstall failed: {err}");
                    std::process::ExitCode::from(1)
                }
            }
        }
        CliAction::SilentUninstallServer {
            server_dir,
            purge_data,
        } => match uninstall_server(&server_dir, &self_exe, !purge_data, true) {
            Ok(out) => {
                trigger_deferred_self_delete(&out);
                std::process::ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("Silent server uninstall failed: {err}");
                std::process::ExitCode::from(1)
            }
        },
        CliAction::GuiInstall => match run_gui(UiLaunch::Install) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("GUI error: {err}");
                std::process::ExitCode::from(1)
            }
        },
        CliAction::GuiUninstallClient => match run_gui(UiLaunch::UninstallClient) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("GUI error: {err}");
                std::process::ExitCode::from(1)
            }
        },
        CliAction::GuiUninstallServer => match run_gui(UiLaunch::UninstallServer) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("GUI error: {err}");
                std::process::ExitCode::from(1)
            }
        },
    }
}
