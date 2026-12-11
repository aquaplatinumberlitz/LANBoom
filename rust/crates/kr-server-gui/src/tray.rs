//! Cross-platform system tray icon for BoomServer (Linux SNI via ksni, Windows Shell_NotifyIconW).
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    CopyInvite,
    Quit,
}

#[derive(Clone)]
pub struct TrayLabels {
    pub title: String,
    pub open: String,
    pub copy_invite: String,
    pub quit: String,
}

pub struct TrayHandle {
    queue: Arc<Mutex<VecDeque<TrayAction>>>,
    #[cfg(target_os = "linux")]
    _handle: ksni::blocking::Handle<LinuxTray>,
    #[cfg(windows)]
    stop_hwnd: usize,
    #[cfg(windows)]
    thread: Option<std::thread::JoinHandle<()>>,
}

impl TrayHandle {
    pub fn spawn(rgba_256: &[u8], labels: TrayLabels) -> Option<Self> {
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        #[cfg(target_os = "linux")]
        {
            let icon = rgba256_to_ksni_icon(rgba_256);
            let tray = LinuxTray {
                queue: Arc::clone(&queue),
                icon,
                labels,
            };
            use ksni::blocking::TrayMethods;
            match tray.spawn() {
                Ok(handle) => Some(Self {
                    queue,
                    _handle: handle,
                }),
                Err(_) => None,
            }
        }
        #[cfg(windows)]
        {
            let _ = rgba_256;
            windows_impl::spawn(queue, labels)
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            let _ = (rgba_256, labels, queue);
            None
        }
    }

    pub fn drain(&self) -> Vec<TrayAction> {
        let Ok(mut q) = self.queue.lock() else {
            return Vec::new();
        };
        q.drain(..).collect()
    }
}

#[cfg(target_os = "linux")]
struct LinuxTray {
    queue: Arc<Mutex<VecDeque<TrayAction>>>,
    icon: ksni::Icon,
    labels: TrayLabels,
}

#[cfg(target_os = "linux")]
impl LinuxTray {
    fn push(&self, action: TrayAction) {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(action);
        }
    }
}

#[cfg(target_os = "linux")]
impl ksni::Tray for LinuxTray {
    fn id(&self) -> String {
        "lanboom-boomserver".to_owned()
    }

    fn title(&self) -> String {
        self.labels.title.clone()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.labels.title.clone(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.push(TrayAction::Show);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem {
                label: self.labels.open.clone(),
                activate: Box::new(|this: &mut Self| this.push(TrayAction::Show)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: self.labels.copy_invite.clone(),
                activate: Box::new(|this: &mut Self| this.push(TrayAction::CopyInvite)),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: self.labels.quit.clone(),
                activate: Box::new(|this: &mut Self| this.push(TrayAction::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

#[cfg(target_os = "linux")]
fn rgba256_to_ksni_icon(rgba_256: &[u8]) -> ksni::Icon {
    // Downsample 256x256 -> 32x32 using 8x8 box filter for a crisp tray icon.
    const SRC: usize = 256;
    const DST: usize = 32;
    const BLOCK: usize = SRC / DST;
    let mut argb = Vec::with_capacity(DST * DST * 4);
    if rgba_256.len() == SRC * SRC * 4 {
        for dy in 0..DST {
            for dx in 0..DST {
                let mut sum = [0u32; 4];
                for sy in 0..BLOCK {
                    for sx in 0..BLOCK {
                        let off = ((dy * BLOCK + sy) * SRC + (dx * BLOCK + sx)) * 4;
                        for c in 0..4 {
                            sum[c] += u32::from(rgba_256[off + c]);
                        }
                    }
                }
                let denom = (BLOCK * BLOCK) as u32;
                let r = (sum[0] / denom) as u8;
                let g = (sum[1] / denom) as u8;
                let b = (sum[2] / denom) as u8;
                let a = (sum[3] / denom) as u8;
                argb.extend_from_slice(&[a, r, g, b]);
            }
        }
        ksni::Icon {
            width: DST as i32,
            height: DST as i32,
            data: argb,
        }
    } else {
        ksni::Icon {
            width: 1,
            height: 1,
            data: vec![255, 16, 130, 224],
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
impl Drop for TrayHandle {
    fn drop(&mut self) {
        if self.stop_hwnd != 0 {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    self.stop_hwnd as windows_sys::Win32::Foundation::HWND,
                    windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                    0,
                    0,
                );
            }
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_impl {
    use super::{TrayAction, TrayHandle, TrayLabels};
    use std::collections::VecDeque;
    use std::ptr::{null, null_mut};
    use std::sync::{Arc, Mutex, mpsc};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetWindowLongPtrW,
        IDI_APPLICATION, LoadIconW, MF_SEPARATOR, MF_STRING, MSG, PostQuitMessage, RegisterClassW,
        SetForegroundWindow, SetWindowLongPtrW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
        TPM_RETURNCMD, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE, WM_CONTEXTMENU,
        WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
    };

    const WM_TRAY: u32 = WM_APP + 71;
    const CMD_SHOW: usize = 1001;
    const CMD_COPY: usize = 1002;
    const CMD_QUIT: usize = 1003;

    struct State {
        queue: Arc<Mutex<VecDeque<TrayAction>>>,
        labels: TrayLabels,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut State;
        match msg {
            WM_TRAY if !state_ptr.is_null() => {
                let state = unsafe { &*state_ptr };
                let event = (lparam & 0xFFFF) as u32;
                if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                    if let Ok(mut q) = state.queue.lock() {
                        q.push_back(TrayAction::Show);
                    }
                    return 0;
                }
                if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                    unsafe {
                        let menu = CreatePopupMenu();
                        if !menu.is_null() {
                            let open_w = wide(&state.labels.open);
                            let copy_w = wide(&state.labels.copy_invite);
                            let quit_w = wide(&state.labels.quit);
                            AppendMenuW(menu, MF_STRING, CMD_SHOW, open_w.as_ptr());
                            AppendMenuW(menu, MF_STRING, CMD_COPY, copy_w.as_ptr());
                            AppendMenuW(menu, MF_SEPARATOR, 0, null());
                            AppendMenuW(menu, MF_STRING, CMD_QUIT, quit_w.as_ptr());
                            let mut pt = POINT { x: 0, y: 0 };
                            GetCursorPos(&mut pt);
                            SetForegroundWindow(hwnd);
                            let cmd = TrackPopupMenu(
                                menu,
                                TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                                pt.x,
                                pt.y,
                                0,
                                hwnd,
                                null(),
                            );
                            DestroyMenu(menu);
                            let action = match cmd as usize {
                                CMD_SHOW => Some(TrayAction::Show),
                                CMD_COPY => Some(TrayAction::CopyInvite),
                                CMD_QUIT => Some(TrayAction::Quit),
                                _ => None,
                            };
                            if let (Some(action), Ok(mut q)) = (action, state.queue.lock()) {
                                q.push_back(action);
                            }
                        }
                    }
                    return 0;
                }
            }
            WM_CLOSE => {
                unsafe {
                    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                    nid.hWnd = hwnd;
                    nid.uID = 1;
                    Shell_NotifyIconW(NIM_DELETE, &nid);
                    DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_DESTROY => {
                if !state_ptr.is_null() {
                    unsafe {
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                        drop(Box::from_raw(state_ptr));
                    }
                }
                unsafe { PostQuitMessage(0) };
                return 0;
            }
            _ => {}
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    pub fn spawn(
        queue: Arc<Mutex<VecDeque<TrayAction>>>,
        labels: TrayLabels,
    ) -> Option<TrayHandle> {
        let (tx, rx) = mpsc::sync_channel::<usize>(1);
        let q2 = Arc::clone(&queue);
        let thread = std::thread::spawn(move || unsafe {
            let hinst = GetModuleHandleW(null());
            let cls = wide("LANBoomServerTrayWnd");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst,
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                cls.as_ptr(),
                cls.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinst,
                null(),
            );
            if hwnd.is_null() {
                let _ = tx.send(0);
                return;
            }
            let tip_w = wide(&labels.title);
            let state = Box::new(State { queue: q2, labels });
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = LoadIconW(hinst, 1 as *const u16);
            if nid.hIcon.is_null() {
                nid.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
            }
            for (dst, &src) in nid.szTip.iter_mut().zip(tip_w.iter().take(127)) {
                *dst = src;
            }
            let added = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
            if !added {
                DestroyWindow(hwnd);
                let _ = tx.send(0);
                return;
            }
            let _ = tx.send(hwnd as usize);
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
        let hwnd = rx.recv().ok()?;
        if hwnd == 0 {
            let _ = thread.join();
            return None;
        }
        Some(TrayHandle {
            queue,
            stop_hwnd: hwnd,
            thread: Some(thread),
        })
    }
}
