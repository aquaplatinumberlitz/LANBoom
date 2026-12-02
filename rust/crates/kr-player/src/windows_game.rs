//! Windows compatibility, process ownership and input integration.
use crate::ime_guard::ChatInputState;
use std::{
    io,
    mem::size_of,
    os::windows::{
        ffi::OsStrExt,
        io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
        process::ExitStatusExt,
    },
    path::Path,
    process::{Child, Command, ExitStatus},
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, ERROR_SUCCESS, HANDLE, HWND, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
        Registry::{
            HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegSetValueExW,
        },
        SystemInformation::{GetVersionExW, OSVERSIONINFOW},
        Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
    },
    UI::{
        Input::{
            Ime::ImmGetDefaultIMEWnd,
            KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_RETURN},
        },
        Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SMTO_BLOCK,
            SMTO_ERRORONEXIT, SendMessageTimeoutW, WM_IME_CONTROL,
        },
    },
};

pub(crate) fn prepare_compat_layer(executable: &Path, high_dpi: bool) {
    let subkey: Vec<_> = r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers"
        .encode_utf16()
        .chain([0])
        .collect();
    let mut name: Vec<_> = executable.as_os_str().encode_wide().collect();
    // Config canonicalizes the install parent. Use the ordinary DOS or UNC
    // name as the AppCompat registry value, without the verbatim prefix.
    if name.starts_with(&[92, 92, 63, 92, 85, 78, 67, 92]) {
        name.drain(2..8);
    } else if name.starts_with(&[92, 92, 63, 92]) {
        name.drain(..4);
    }
    name.push(0);
    let layer = if high_dpi {
        "~ RUNASINVOKER HIGHDPIAWARE"
    } else {
        "~ RUNASINVOKER"
    };
    let value: Vec<_> = layer.encode_utf16().chain([0]).collect();
    let mut key = null_mut();
    // SAFETY: The strings are terminated, data is sized in bytes, and the
    // acquired key is closed here. Registry access is best-effort.
    unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &mut key,
            null_mut(),
        ) == ERROR_SUCCESS
        {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * size_of::<u16>()) as u32,
            );
            RegCloseKey(key);
        }
    }
}

pub(crate) struct JobObject(OwnedHandle);
impl JobObject {
    pub(crate) fn new() -> io::Result<Self> {
        // SAFETY: Default security attributes create a non-inheritable
        // handle. A non-null returned handle is owned by this job.
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: The handle is live, and the class and length match limits.
        if unsafe {
            SetInformationJobObject(
                job.0.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    pub(crate) fn spawn(&self, command: &mut Command) -> io::Result<Child> {
        let mut child = command.spawn()?;
        if let Err(error) = self.assign_handle(child.as_raw_handle()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok(child)
    }

    fn assign_handle(&self, process: HANDLE) -> io::Result<()> {
        // SAFETY: Both handles are owned and live for this call.
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) } != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) && legacy_parent_job(process) {
            return Ok(());
        }
        Err(error)
    }
}

fn legacy_parent_job(process: HANDLE) -> bool {
    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    let mut in_job = 0;
    // SAFETY: Both out parameters are initialized and writable; the child
    // handle stays live. Nested jobs are supported starting with Windows 8.
    unsafe {
        GetVersionExW(&mut version) != 0
            && (version.dwMajorVersion, version.dwMinorVersion) < (6, 2)
            && IsProcessInJob(process, null_mut(), &mut in_job) != 0
            && in_job != 0
    }
}

pub(crate) struct ImeGuard {
    stop: Option<mpsc::Sender<()>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl ImeGuard {
    pub(crate) fn start(child: &Child) -> io::Result<Self> {
        let pid = child.id();
        let process = child.as_handle().try_clone_to_owned()?;
        let (stop, done) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("game-ime".into())
            .spawn(move || {
                let mut input = ChatInputState::default();
                let mut window = null_mut();
                let mut closed_ime = null_mut();
                // SAFETY: The cloned process handle stays live in the worker.
                while unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } == WAIT_TIMEOUT {
                    let foreground = game_foreground(pid);
                    if !foreground.is_null() && foreground != window {
                        input = ChatInputState::default();
                        window = foreground;
                        closed_ime = null_mut();
                    }
                    // SAFETY: The virtual-key queries are read-only.
                    let (enter, escape) = unsafe {
                        (
                            GetAsyncKeyState(VK_RETURN.into()) < 0,
                            GetAsyncKeyState(VK_ESCAPE.into()) < 0,
                        )
                    };
                    let chatting = input.update(!foreground.is_null(), enter, escape);
                    if !foreground.is_null() {
                        // SAFETY: The foreground handle is from a window owned by
                        // the session PID. A disappearing window yields no IME.
                        let ime = unsafe { ImmGetDefaultIMEWnd(foreground) };
                        if !ime.is_null() && game_foreground(pid) == foreground {
                            if chatting {
                                if closed_ime == ime
                                    && ime_control(ime, IMC_SETOPENSTATUS, 1).is_some()
                                {
                                    closed_ime = null_mut();
                                }
                            } else if ime_control(ime, IMC_GETOPENSTATUS, 0)
                                .is_some_and(|open| open != 0)
                                && ime_control(ime, IMC_SETOPENSTATUS, 0).is_some()
                            {
                                closed_ime = ime;
                            }
                        }
                    }
                    if done.recv_timeout(Duration::from_millis(50))
                        != Err(mpsc::RecvTimeoutError::Timeout)
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            stop: Some(stop),
            worker: Some(worker),
        })
    }
}
impl Drop for ImeGuard {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn game_foreground(pid: u32) -> HWND {
    let mut owner = 0;
    // SAFETY: The out parameter points to a writable PID; no window is owned.
    unsafe {
        let window = GetForegroundWindow();
        if !window.is_null() && GetWindowThreadProcessId(window, &mut owner) != 0 && owner == pid {
            window
        } else {
            null_mut()
        }
    }
}

// The game's input context belongs to another process. Send the equivalent of
// ImmGet/SetOpenStatus to its default IME window with a bounded wait.
const IMC_GETOPENSTATUS: usize = 5;
const IMC_SETOPENSTATUS: usize = 6;

fn ime_control(ime: HWND, command: usize, open: isize) -> Option<usize> {
    let mut result = 0;
    // SAFETY: No pointers are passed in the message payload. The result
    // pointer stays live, and an unresponsive window cannot block teardown.
    let sent = unsafe {
        SendMessageTimeoutW(
            ime,
            WM_IME_CONTROL,
            command,
            open,
            SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
            15,
            &mut result,
        )
    };
    (sent != 0).then_some(result)
}

// Keep privileged commands fixed: the only inputs are the installed program
// paths, used as netsh arguments. No script from the archive is elevated.
pub(crate) fn allow_lan(launcher: &Path, companion: &Path) -> io::Result<()> {
    use windows_sys::Win32::{
        System::SystemInformation::GetSystemDirectoryW, UI::WindowsAndMessaging::SW_HIDE,
    };
    let mut system = [0u16; 260];
    // SAFETY: The buffer is writable for the supplied capacity.
    let n = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) } as usize;
    if n == 0 || n >= system.len() {
        return Err(io::Error::other("Windows system directory unavailable"));
    }
    use std::os::windows::ffi::OsStringExt;
    let executable =
        std::path::PathBuf::from(std::ffi::OsString::from_wide(&system[..n])).join("netsh.exe");
    if [launcher, companion].iter().any(|path| {
        path.as_os_str()
            .encode_wide()
            .any(|ch| matches!(ch, 0..=31 | 34))
    }) {
        return Err(io::Error::other("invalid Windows program path"));
    }
    let names = [launcher, companion].map(|path| {
        let mut p: Vec<_> = path.as_os_str().encode_wide().collect();
        if p.starts_with(&[92, 92, 63, 92]) {
            p.drain(..4);
        }
        String::from_utf16_lossy(&p)
    });
    // An elevated built-in PowerShell runs fixed netsh commands in one UAC
    // prompt. Encode paths as UTF-16 literals with single quotes escaped.
    let mut script = String::from("$ErrorActionPreference='Stop';");
    for (kind, name) in ["Launcher", "Companion"].into_iter().zip(names) {
        use sha2::{Digest, Sha256};
        let hash: String = Sha256::digest(name.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let rule = format!("LANBoom-{kind}-{hash}");
        let name = name.replace('\'', "''");
        use std::fmt::Write;
        let _ = write!(
            script,
            "& ([IO.Path]::Combine([Environment]::SystemDirectory,'netsh.exe')) advfirewall firewall delete rule 'name={rule}' | Out-Null; & ([IO.Path]::Combine([Environment]::SystemDirectory,'netsh.exe')) advfirewall firewall add rule 'name={rule}' dir=in action=allow 'program={name}' protocol=UDP remoteip=LocalSubnet profile=private,domain enable=yes | Out-Null; if($LASTEXITCODE -ne 0){{exit 1}};"
        );
    }
    // Quote complete PowerShell script for Windows' command-line parser:
    // paths cannot contain double quotes, and the script ends in ';'.
    let args = format!("-NoProfile -NonInteractive -Command \"{script}\"");
    let powershell = executable
        .with_file_name("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    let child = shell_run(&powershell, &args, SW_HIDE)?;
    if child.wait()?.success() {
        Ok(())
    } else {
        Err(io::Error::other("netsh failed"))
    }
}

struct ElevatedCommand(OwnedHandle);
impl ElevatedCommand {
    fn wait(&self) -> io::Result<ExitStatus> {
        let mut code = 0;
        let handle = self.0.as_raw_handle();
        // SAFETY: The process handle and exit code buffer are both live.
        unsafe {
            if WaitForSingleObject(handle, INFINITE) == WAIT_OBJECT_0
                && GetExitCodeProcess(handle, &mut code) != 0
            {
                Ok(ExitStatus::from_raw(code))
            } else {
                Err(io::Error::last_os_error())
            }
        }
    }
}

fn shell_run(program: &Path, arguments: &str, show: i32) -> io::Result<ElevatedCommand> {
    let executable: Vec<_> = program.as_os_str().encode_wide().chain([0]).collect();
    let verb: Vec<_> = "runas".encode_utf16().chain([0]).collect();
    let arguments: Vec<_> = arguments.encode_utf16().chain([0]).collect();
    let mut entry = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: executable.as_ptr(),
        lpParameters: arguments.as_ptr(),
        nShow: show,
        ..Default::default()
    };
    // SAFETY: Buffers are terminated and live through synchronous dispatch.
    if unsafe { ShellExecuteExW(&mut entry) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if entry.hProcess.is_null() {
        return Err(io::Error::other("Windows process handle missing"));
    }
    // SAFETY: NOCLOSEPROCESS transfers ownership of this non-null handle.
    Ok(ElevatedCommand(unsafe {
        OwnedHandle::from_raw_handle(entry.hProcess)
    }))
}

pub(crate) fn save_text_path() -> io::Result<Option<std::path::PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut file = [0u16; 32768];
    for (dst, src) in file.iter_mut().zip("LANBoom-recovery.txt".encode_utf16()) {
        *dst = src;
    }
    let filter: Vec<_> = "Text (*.txt)\0*.txt\0\0".encode_utf16().collect();
    let extension: Vec<_> = "txt\0".encode_utf16().collect();
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as u32,
        lpstrDefExt: extension.as_ptr(),
        Flags: OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    // SAFETY: The dialog writes to the live buffer, bounded by nMaxFile.
    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        // SAFETY: Reads the error from the immediately preceding dialog.
        return if unsafe { CommDlgExtendedError() } == 0 {
            Ok(None)
        } else {
            Err(io::Error::other("Windows save dialog failed"))
        };
    }
    let n = file.iter().position(|ch| *ch == 0).unwrap_or(file.len());
    Ok(Some(std::ffi::OsString::from_wide(&file[..n]).into()))
}
