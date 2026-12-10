//! S1 desktop host (Windows) and local operator CLI (Linux).
#![cfg_attr(windows, windows_subsystem = "windows")]
#![deny(unsafe_code)]

#[cfg(windows)]
#[allow(unsafe_code)]
#[path = "boom_server/windows.rs"]
mod windows;

#[cfg(windows)]
fn main() {
    windows::main();
}

#[cfg(not(windows))]
fn main() -> std::io::Result<()> {
    use kr_service::self_host::{self, Action, Settings};
    use std::{io, path::PathBuf};
    use tokio::sync::{mpsc, watch};

    let mut args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let mut cli_unlock_all = false;
    args.retain(|arg| {
        if arg == "--unlock-all" {
            cli_unlock_all = true;
            false
        } else {
            true
        }
    });
    let state =
        PathBuf::from(std::env::var_os("BOOM_STATE").unwrap_or("/var/lib/boom-server".into()));
    match args.as_slice() {
        [command] if !cli_unlock_all && command == "gui" => {
            let exe = std::env::current_exe()?;
            let bin_dir = exe.parent().ok_or_else(|| {
                io::Error::other("boom-server must be inside the bundle's bin/ folder")
            })?;
            let root = bin_dir.parent().ok_or_else(|| {
                io::Error::other("boom-server must be inside the bundle's bin/ folder")
            })?;
            let gui = [root.join("BoomServer"), bin_dir.join("boom-server-gui")]
                .into_iter()
                .find(|candidate| candidate.is_file())
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        "BoomServer desktop GUI binary is not installed in this bundle",
                    )
                })?;
            let status = std::process::Command::new(&gui).status()?;
            if !status.success() {
                std::process::exit(status.code().unwrap_or(1));
            }
            Ok(())
        }
        [command] if !cli_unlock_all && command == "invite" => {
            println!("{}", self_host::invite(&state)?);
            Ok(())
        }
        [command] if !cli_unlock_all && command == "short-invite" => {
            println!("{}", self_host::short_invite(&state)?);
            Ok(())
        }
        [command] if !cli_unlock_all && command == "admin-url" => {
            println!("{}", self_host::admin_url(&state)?);
            Ok(())
        }
        [command] if !cli_unlock_all && command == "backup" => {
            self_host::state_dir(&state)?;
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            println!("{}", runtime.block_on(self_host::backup(&state))?.display());
            Ok(())
        }
        [] | [_] if args.is_empty() || args[0] == "serve" => {
            if cli_unlock_all {
                self_host::state_dir(&state)?;
                let mut prefs = self_host::preferences(&state).unwrap_or_default();
                prefs.unlock_all = true;
                self_host::save_preferences(&state, &prefs)?;
                let db = state.join("accounts.sqlite");
                if db.is_file()
                    && let Ok(mut store) = kr_service::accounts::Store::open_existing(&db)
                {
                    let admin = kr_service::accounts::Admin {
                        actor: "boom-server-cli",
                        reason: "cli:--unlock-all",
                    };
                    let _ = store.set_unlock_all_override(&admin, true, None);
                }
            }
            // Prebuilt game-rule JSON ships in the bundle; BOOM_GAME only
            // re-exports from a KR 00967 folder for dev/build.
            let game = self_host::game_from_environment();
            let name = std::env::var("BOOM_NAME").unwrap_or_else(|_| "Boom Server".into());
            let path = std::env::current_exe()?;
            let root = path
                .parent()
                .and_then(|p| p.parent())
                .ok_or_else(|| {
                    io::Error::other("boom-server must be inside the bundle's bin/ folder")
                })?
                .to_owned();
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(4)
                .enable_all()
                .build()?;
            runtime.block_on(async move {
                let (action, receive) = mpsc::channel::<Action>(4);
                let (status, mut updates) = watch::channel(self_host::Status::default());
                let signals = tokio::spawn(self_host::command_line_stop(action));
                let print_status = tokio::spawn(async move {
                    let mut was_ready = false;
                    let mut relay = false;
                    let mut phase = self_host::Phase::Idle;
                    while updates.changed().await.is_ok() {
                        let current = updates.borrow_and_update();
                        if current.phase != phase {
                            phase = current.phase;
                            if let Some(step) = phase.step() {
                                eprintln!(
                                    "Boom Server step {step}/{}: {}",
                                    self_host::Phase::STEPS,
                                    phase.label()
                                );
                            }
                        }
                        if current.ready != was_ready {
                            eprintln!("Boom Server ready: {}", current.ready);
                            if current.ready && !current.short_invite.is_empty() {
                                eprintln!("Boom Server short invite: {}", current.short_invite);
                            }
                            was_ready = current.ready;
                        }
                        if current.relay_online != relay {
                            eprintln!("Boom Server relay connected: {}", current.relay_online);
                            relay = current.relay_online;
                        }
                    }
                });
                let result = self_host::listen(
                    root,
                    state,
                    Settings { name, game },
                    self_host::bind_from_environment()?,
                    self_host::network_from_environment()?,
                    receive,
                    status,
                )
                .await;
                signals.abort();
                print_status.abort();
                result
            })
        }
        _ => Err(io::Error::other(
            "usage: boom-server [serve|gui|invite|short-invite|backup|admin-url] [--unlock-all]",
        )),
    }
}
