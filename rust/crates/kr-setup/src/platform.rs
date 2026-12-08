//! OS integration helpers: default per-user folders, hidden .lnk creation, HKCU Uninstall
//! registry entries, running-process lock checks, folder picker, and clean self-removal.
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutSpec {
    pub link_name: String,
    pub target_exe: PathBuf,
    pub working_dir: PathBuf,
    pub icon_exe: PathBuf,
    pub desktop: bool,
    pub start_menu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UninstallEntrySpec {
    pub key_name: String,
    pub display_name: String,
    pub display_version: String,
    pub publisher: String,
    pub install_location: PathBuf,
    pub display_icon_exe: PathBuf,
    pub setup_exe_in_install: PathBuf,
    pub uninstall_flag: String,
    pub estimated_size_kb: u32,
}

#[cfg(windows)]
mod imp {
    use super::{ShortcutSpec, UninstallEntrySpec};
    use std::{
        ffi::OsStr,
        fs, io,
        os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, process::CommandExt},
        path::{Path, PathBuf},
        process::Command,
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        Storage::FileSystem::{
            FILE_SHARE_NONE, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW, OPEN_EXISTING,
        },
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
            RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
        },
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const UNINSTALL_ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

    fn to_wide_nul(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(Some(0)).collect()
    }

    pub fn default_client_dir() -> PathBuf {
        base_local_app_data().join("LANBoom")
    }

    pub fn default_server_dir() -> PathBuf {
        base_local_app_data().join("Programs").join("BoomServer")
    }

    pub fn default_server_state_dir() -> Option<PathBuf> {
        Some(base_local_app_data().join("BoomServer"))
    }

    fn base_local_app_data() -> PathBuf {
        if let Some(dir) = std::env::var_os("LOCALAPPDATA")
            && !dir.is_empty()
        {
            return PathBuf::from(dir);
        }
        if let Some(profile) = std::env::var_os("USERPROFILE")
            && !profile.is_empty()
        {
            return PathBuf::from(profile).join("AppData").join("Local");
        }
        PathBuf::from(".")
    }

    pub fn is_file_locked(path: &Path) -> bool {
        if !path.exists() {
            return false;
        }
        let open = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(FILE_SHARE_NONE)
            .attributes(0)
            .access_mode(0xC000_0000) // GENERIC_READ | GENERIC_WRITE
            .open(path);
        let _ = OPEN_EXISTING;
        open.is_err()
    }

    pub fn pick_folder(initial: &Path) -> Option<PathBuf> {
        let output = Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                r#"
                [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
                Add-Type -AssemblyName System.Windows.Forms
                $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
                if ($env:KR_PICK_INIT -and (Test-Path -LiteralPath $env:KR_PICK_INIT)) {
                    $dlg.SelectedPath = $env:KR_PICK_INIT
                }
                if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
                    [Console]::Out.Write($dlg.SelectedPath)
                }
                "#,
            ])
            .env("KR_PICK_INIT", initial)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let chosen = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!chosen.is_empty()).then(|| PathBuf::from(chosen))
    }

    pub fn create_shortcuts(spec: &ShortcutSpec) -> io::Result<()> {
        if !spec.desktop && !spec.start_menu {
            return Ok(());
        }
        let output = Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                r#"
                $ErrorActionPreference = 'Stop'
                $shell = New-Object -ComObject WScript.Shell
                function Write-Lnk([string]$dir, [bool]$makeDir) {
                    if ($makeDir -and -not (Test-Path -LiteralPath $dir)) {
                        [void][System.IO.Directory]::CreateDirectory($dir)
                    }
                    $lnkPath = Join-Path $dir "$env:KR_LNK_NAME.lnk"
                    $lnk = $shell.CreateShortcut($lnkPath)
                    $lnk.TargetPath = $env:KR_LNK_TARGET
                    $lnk.WorkingDirectory = $env:KR_LNK_WORKDIR
                    $lnk.IconLocation = "$env:KR_LNK_ICON,0"
                    $lnk.Save()
                }
                if ($env:KR_LNK_DESKTOP -eq '1') {
                    Write-Lnk ([Environment]::GetFolderPath('DesktopDirectory')) $false
                }
                if ($env:KR_LNK_START -eq '1') {
                    $programs = Join-Path ([Environment]::GetFolderPath('Programs')) 'LANBoom'
                    Write-Lnk $programs $true
                }
                "#,
            ])
            .env("KR_LNK_NAME", &spec.link_name)
            .env("KR_LNK_TARGET", &spec.target_exe)
            .env("KR_LNK_WORKDIR", &spec.working_dir)
            .env("KR_LNK_ICON", &spec.icon_exe)
            .env("KR_LNK_DESKTOP", if spec.desktop { "1" } else { "0" })
            .env("KR_LNK_START", if spec.start_menu { "1" } else { "0" })
            .creation_flags(CREATE_NO_WINDOW)
            .output()?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(io::Error::other(if err.is_empty() {
                "failed to create Windows shortcuts".to_owned()
            } else {
                format!("failed to create Windows shortcuts: {err}")
            }));
        }
        Ok(())
    }

    pub fn remove_shortcuts(link_name: &str) -> io::Result<()> {
        let status = Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                r#"
                $ErrorActionPreference = 'SilentlyContinue'
                $desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) "$env:KR_LNK_NAME.lnk"
                if (Test-Path -LiteralPath $desktop) { Remove-Item -LiteralPath $desktop -Force }
                $folder = Join-Path ([Environment]::GetFolderPath('Programs')) 'LANBoom'
                $startLnk = Join-Path $folder "$env:KR_LNK_NAME.lnk"
                if (Test-Path -LiteralPath $startLnk) { Remove-Item -LiteralPath $startLnk -Force }
                if ((Test-Path -LiteralPath $folder) -and (@(Get-ChildItem -LiteralPath $folder -Force).Count -eq 0)) {
                    Remove-Item -LiteralPath $folder -Force
                }
                "#,
            ])
            .env("KR_LNK_NAME", link_name)
            .creation_flags(CREATE_NO_WINDOW)
            .status()?;
        if !status.success() {
            return Err(io::Error::other("failed to remove shortcuts"));
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    fn set_reg_sz(hkey: HKEY, name: &str, value: &OsStr) -> io::Result<()> {
        let name_w = to_wide_nul(OsStr::new(name));
        let val_w = to_wide_nul(value);
        let byte_len = u32::try_from(val_w.len() * 2).map_err(io::Error::other)?;
        let rc = unsafe {
            RegSetValueExW(
                hkey,
                name_w.as_ptr(),
                0,
                REG_SZ,
                val_w.as_ptr().cast::<u8>(),
                byte_len,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    fn set_reg_dword(hkey: HKEY, name: &str, value: u32) -> io::Result<()> {
        let name_w = to_wide_nul(OsStr::new(name));
        let bytes = value.to_le_bytes();
        let rc = unsafe {
            RegSetValueExW(
                hkey,
                name_w.as_ptr(),
                0,
                REG_DWORD,
                bytes.as_ptr(),
                bytes.len() as u32,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    pub fn write_uninstall_entry(spec: &UninstallEntrySpec) -> io::Result<()> {
        let subkey = format!("{UNINSTALL_ROOT}\\{}", spec.key_name);
        let subkey_w = to_wide_nul(OsStr::new(&subkey));
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey_w.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        let result = (|| {
            set_reg_sz(hkey, "DisplayName", OsStr::new(&spec.display_name))?;
            set_reg_sz(hkey, "DisplayVersion", OsStr::new(&spec.display_version))?;
            set_reg_sz(hkey, "Publisher", OsStr::new(&spec.publisher))?;
            set_reg_sz(hkey, "InstallLocation", spec.install_location.as_os_str())?;
            let icon_str = format!("{},0", spec.display_icon_exe.display());
            set_reg_sz(hkey, "DisplayIcon", OsStr::new(&icon_str))?;
            let uninstall_cmd = format!(
                "\"{}\" {}",
                spec.setup_exe_in_install.display(),
                spec.uninstall_flag
            );
            set_reg_sz(hkey, "UninstallString", OsStr::new(&uninstall_cmd))?;
            set_reg_dword(hkey, "NoModify", 1)?;
            set_reg_dword(hkey, "NoRepair", 1)?;
            set_reg_dword(hkey, "EstimatedSize", spec.estimated_size_kb)?;
            Ok(())
        })();
        unsafe {
            RegCloseKey(hkey);
        }
        result
    }

    #[allow(unsafe_code)]
    pub fn register_uri_scheme(scheme: &str, target_exe: &Path) -> io::Result<()> {
        let root_key = format!(r"Software\Classes\{scheme}");
        let icon_key = format!(r"{root_key}\DefaultIcon");
        let cmd_key = format!(r"{root_key}\shell\open\command");
        let create_key = |subkey: &str| -> io::Result<HKEY> {
            let subkey_w = to_wide_nul(OsStr::new(subkey));
            let mut hkey: HKEY = std::ptr::null_mut();
            let rc = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    subkey_w.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    std::ptr::null(),
                    &mut hkey,
                    std::ptr::null_mut(),
                )
            };
            if rc != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(rc as i32));
            }
            Ok(hkey)
        };

        let hroot = create_key(&root_key)?;
        let res_root = (|| {
            set_reg_sz(hroot, "", OsStr::new("URL:LANBoom Invite Protocol"))?;
            set_reg_sz(hroot, "URL Protocol", OsStr::new(""))
        })();
        unsafe {
            RegCloseKey(hroot);
        }
        res_root?;

        let hicon = create_key(&icon_key)?;
        let icon_val = format!("{},0", target_exe.display());
        let res_icon = set_reg_sz(hicon, "", OsStr::new(&icon_val));
        unsafe {
            RegCloseKey(hicon);
        }
        res_icon?;

        let hcmd = create_key(&cmd_key)?;
        let cmd_val = format!("\"{}\" \"%1\"", target_exe.display());
        let res_cmd = set_reg_sz(hcmd, "", OsStr::new(&cmd_val));
        unsafe {
            RegCloseKey(hcmd);
        }
        res_cmd
    }

    #[allow(unsafe_code)]
    pub fn remove_uri_scheme(scheme: &str) -> io::Result<()> {
        let subkey = format!(r"Software\Classes\{scheme}");
        let subkey_w = to_wide_nul(OsStr::new(&subkey));
        let rc = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, subkey_w.as_ptr()) };
        if rc != ERROR_SUCCESS && rc != ERROR_FILE_NOT_FOUND {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    pub fn remove_uninstall_entry(key_name: &str) -> io::Result<()> {
        let subkey = format!("{UNINSTALL_ROOT}\\{key_name}");
        let subkey_w = to_wide_nul(OsStr::new(&subkey));
        let rc = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, subkey_w.as_ptr()) };
        if rc != ERROR_SUCCESS && rc != ERROR_FILE_NOT_FOUND {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        Ok(())
    }

    pub fn launch_detached(exe: &Path) -> io::Result<()> {
        let dir = exe
            .parent()
            .ok_or_else(|| io::Error::other("missing executable parent"))?;
        Command::new(exe).current_dir(dir).spawn()?;
        Ok(())
    }

    #[allow(unsafe_code)]
    pub fn schedule_self_delete(setup_exe: &Path, dir: &Path, keep_dir_if_nonempty: bool) {
        let exe_w = to_wide_nul(setup_exe.as_os_str());
        let dir_w = to_wide_nul(dir.as_os_str());
        unsafe {
            MoveFileExW(
                exe_w.as_ptr(),
                std::ptr::null(),
                MOVEFILE_DELAY_UNTIL_REBOOT,
            );
            if !keep_dir_if_nonempty {
                MoveFileExW(
                    dir_w.as_ptr(),
                    std::ptr::null(),
                    MOVEFILE_DELAY_UNTIL_REBOOT,
                );
            }
        }
        let _ = Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                r#"
                for ($i = 0; $i -lt 30; $i++) {
                    Start-Sleep -Milliseconds 150
                    if (Test-Path -LiteralPath $env:KR_DEL_EXE) {
                        Remove-Item -LiteralPath $env:KR_DEL_EXE -Force -ErrorAction SilentlyContinue
                    }
                    if (-not (Test-Path -LiteralPath $env:KR_DEL_EXE)) {
                        if (Test-Path -LiteralPath $env:KR_DEL_DIR) {
                            if (@(Get-ChildItem -LiteralPath $env:KR_DEL_DIR -Force).Count -eq 0) {
                                Remove-Item -LiteralPath $env:KR_DEL_DIR -Force -ErrorAction SilentlyContinue
                            }
                        }
                        break
                    }
                }
                "#,
            ])
            .env("KR_DEL_EXE", setup_exe)
            .env("KR_DEL_DIR", dir)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{ShortcutSpec, UninstallEntrySpec};
    use std::{
        io,
        path::{Path, PathBuf},
        process::Command,
    };

    pub fn default_client_dir() -> PathBuf {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".local/share/LANBoom")
    }

    pub fn default_server_dir() -> PathBuf {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".local/share/BoomServer")
    }

    pub fn default_server_state_dir() -> Option<PathBuf> {
        None
    }

    pub fn is_file_locked(_path: &Path) -> bool {
        false
    }

    pub fn pick_folder(initial: &Path) -> Option<PathBuf> {
        let output = Command::new("zenity")
            .args(["--file-selection", "--directory"])
            .arg(format!("--filename={}/", initial.display()))
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let chosen = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!chosen.is_empty()).then(|| PathBuf::from(chosen))
    }

    pub fn create_shortcuts(_spec: &ShortcutSpec) -> io::Result<()> {
        Ok(())
    }

    pub fn remove_shortcuts(_link_name: &str) -> io::Result<()> {
        Ok(())
    }

    pub fn write_uninstall_entry(_spec: &UninstallEntrySpec) -> io::Result<()> {
        Ok(())
    }

    pub fn remove_uninstall_entry(_key_name: &str) -> io::Result<()> {
        Ok(())
    }

    pub fn register_uri_scheme(_scheme: &str, _target_exe: &Path) -> io::Result<()> {
        Ok(())
    }

    pub fn remove_uri_scheme(_scheme: &str) -> io::Result<()> {
        Ok(())
    }

    pub fn launch_detached(exe: &Path) -> io::Result<()> {
        let dir = exe
            .parent()
            .ok_or_else(|| io::Error::other("missing executable parent"))?;
        Command::new(exe).current_dir(dir).spawn()?;
        Ok(())
    }

    pub fn schedule_self_delete(_setup_exe: &Path, _dir: &Path, _keep_dir_if_nonempty: bool) {}
}

pub use imp::{
    create_shortcuts, default_client_dir, default_server_dir, default_server_state_dir,
    is_file_locked, launch_detached, pick_folder, register_uri_scheme, remove_shortcuts,
    remove_uninstall_entry, remove_uri_scheme, schedule_self_delete, write_uninstall_entry,
};

#[allow(dead_code)]
pub fn default_uninstall_command(exe_in_dir: &Path, flag: &str) -> String {
    format!("\"{}\" {flag}", exe_in_dir.display())
}
