//! Trilingual (VI / EN / KO) UI copy matching Windows BoomServer.exe.

pub type Text = [&'static str; 3];

pub const LANGUAGES: [&str; 3] = ["vi", "en", "ko"];
pub const LANGUAGE_NAMES: [&str; 3] = ["Tiếng Việt", "English", "한국어"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Vi = 0,
    En = 1,
    Ko = 2,
}

impl Language {
    pub fn from_code(code: &str) -> Option<Self> {
        let lower = code.trim().to_ascii_lowercase();
        if lower.starts_with("vi") {
            Some(Self::Vi)
        } else if lower.starts_with("en") {
            Some(Self::En)
        } else if lower.starts_with("ko") {
            Some(Self::Ko)
        } else {
            None
        }
    }

    pub fn detect_system() -> Self {
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(var)
                && let Some(lang) = Self::from_code(&val)
            {
                return lang;
            }
        }
        Self::Vi
    }

    pub fn code(self) -> &'static str {
        LANGUAGES[self as usize]
    }

    pub fn tr(self, text: Text) -> &'static str {
        text[self as usize]
    }
}

pub const TITLE: Text = ["BoomServer", "BoomServer", "BoomServer"];
pub const SUBTITLE: Text = [
    "Quản trị & Tự dựng Server riêng",
    "Self-Hosted Dedicated Server",
    "직접 여는 전용 서버",
];
pub const RUNNING: Text = ["Đang chạy", "Running", "실행 중"];
pub const STOPPED: Text = ["Đã dừng", "Stopped", "중지됨"];
pub const STOPPING: Text = [
    "Đang dừng Server…",
    "Stopping the server…",
    "서버를 중지하는 중…",
];
pub const STARTING: Text = ["Đang khởi động", "Starting", "시작하는 중"];
pub const FAILED: Text = [
    "Không chạy được Server",
    "The server could not run",
    "서버를 실행할 수 없습니다",
];
pub const STEP: Text = ["Bước", "Step", "단계"];
pub const STEPS: [Text; 3] = [
    [
        "Kiểm tra gói và dữ liệu luật chơi",
        "Check the bundle and game data",
        "패키지와 게임 데이터 확인",
    ],
    [
        "Chuẩn bị tài khoản Host",
        "Prepare the Host account",
        "Host 계정 준비",
    ],
    ["Khởi động Server", "Start the server", "서버 시작"],
];
pub const LAN: Text = ["Chơi qua LAN", "LAN only", "LAN 전용"];
pub const RELAY_ON: Text = ["Đã kết nối relay", "Relay connected", "릴레이 연결됨"];
pub const RELAY_WAIT: Text = [
    "Đang kết nối relay…",
    "Connecting to relay…",
    "릴레이 연결 중…",
];
pub const ONLINE_PLAYERS: Text = ["người online", "online", "명 접속"];
pub const OPEN_ROOMS: Text = ["phòng", "rooms", "방"];
pub const NAME: Text = ["Tên Server", "Server name", "서버 이름"];
pub const NAME_PLACEHOLDER: Text = ["Boom Server", "Boom Server", "Boom Server"];
pub const INVITE: Text = ["Mã mời Server", "Server invite", "서버 초대 코드"];
pub const INVITE_OFFLINE_LABEL: Text = [
    "Mã mời đầy đủ Offline (S1-…)",
    "Full offline invite (S1-…)",
    "전체 오프라인 초대 코드 (S1-…)",
];
pub const INVITE_EMPTY: Text = [
    "Bấm Chạy để tạo mã mời SV-…",
    "Press Run to generate your SV-… invite code",
    "실행을 누르면 SV-… 초대 코드가 생성됩니다",
];
pub const COPY_TEXT: Text = ["Sao chép mã", "Copy code", "코드 복사"];
pub const COPY_FULL_INVITE: Text = [
    "Sao chép mã đầy đủ Offline (S1-…)",
    "Copy full offline invite (S1-…)",
    "전체 오프라인 코드 복사 (S1-…)",
];
pub const COPIED: Text = ["Đã chép ✓", "Copied ✓", "복사됨 ✓"];
pub const RUN: Text = ["Chạy", "Run", "실행"];
pub const STOP: Text = ["Dừng", "Stop", "중지"];
pub const BACKUP_TEXT: Text = ["Sao lưu", "Back up", "백업"];
pub const SETTINGS_TEXT: Text = ["Cài đặt", "Settings", "설정"];
pub const BACK_TEXT: Text = ["Quay lại", "Back", "돌아가기"];
pub const ADMIN_TEXT: Text = ["Quản trị GM", "GM Admin", "GM 관리"];
pub const LOG_TEXT: Text = ["Mở log", "Open log", "로그 열기"];
pub const COPY_MSG: Text = ["Chép thông báo", "Copy message", "메시지 복사"];
pub const IDLE_HINT: Text = [
    "Đặt tên Server rồi bấm Chạy. Mã mời gọn (SV-…) sẽ hiện ở trên khi Server sẵn sàng.",
    "Name the server and press Run. Your short SV-… invite appears above once ready.",
    "서버 이름을 정하고 실행을 누르세요. 준비되면 위에 짧은 SV-… 초대 코드가 나타납니다.",
];
pub const READY_HINT: Text = [
    "Gửi mã SV-… cho bạn bè (dùng Cài đặt → Sao chép mã đầy đủ Offline S1-… nếu chơi Offline khác mạng LAN). Bấm Quản trị GM để mở Web Admin 7 tab.",
    "Share the SV-… code with friends (use Settings → Copy full offline S1-… code if offline across subnets). Click GM Admin for the 7-tab Web Admin.",
    "친구에게 SV-… 코드를 보내세요 (오프라인 다른 서브넷은 설정 → 전체 오프라인 코드 복사 사용). GM 관리 버튼으로 7탭 웹 관리자를 엽니다.",
];
pub const BACKED_UP: Text = ["Đã sao lưu:", "Backed up:", "백업 완료:"];
pub const BACKUP_FAILED: Text = ["Sao lưu lỗi:", "Backup failed:", "백업 실패:"];
pub const ADMIN_OPENED: Text = [
    "Đã mở trang Quản trị GM trên trình duyệt.",
    "Opened GM Admin page in your browser.",
    "브라우저에서 GM 관리 페이지를 열었습니다.",
];
pub const ADMIN_NOT_READY: Text = [
    "Hãy bấm Chạy và chờ Server sẵn sàng trước khi mở Quản trị GM.",
    "Press Run and wait until the server is online before opening GM Admin.",
    "GM 관리를 열기 전에 실행을 눌러 서버가 켜질 때까지 기다려 주세요.",
];
pub const UNLOCK_ALL_LABEL: Text = [
    "Mở khóa 100% vật phẩm (Unlock All)",
    "Unlock All 100% items",
    "모든 아이템 100% 해금",
];
pub const UNLOCK_ALL_BADGE: Text = ["Unlock All 100%", "Unlock All 100%", "Unlock All 100%"];
pub const UNLOCK_ALL_HINT: Text = [
    "Mở 100% nhân vật, Pet, trang phục và Siêu thị miễn phí cho cả Server. Đổi ngay trên Web Admin hoặc dừng/chạy lại để áp dụng.",
    "Unlocks 100% of characters, Pets, outfits and free Shop server-wide. Toggle live in Web Admin or restart the server to apply.",
    "서버 전체의 캐릭터, 펫, 의상과 무료 상점을 100% 해금합니다. 웹 관리자에서 즉시 전환하거나 서버를 재시작하면 적용됩니다.",
];
pub const SHOW_FULL_INVITE: Text = [
    "Hiện mã đầy đủ (S1-…) ở màn hình chính",
    "Show full invite (S1-…) on main screen",
    "메인 화면에 전체 코드 (S1-…) 표시",
];
pub const BACKUP_FOLDER_LABEL: Text = [
    "Thư mục nhận bản sao lưu bổ sung (tuỳ chọn, đường dẫn tuyệt đối)",
    "Extra manual backup folder (optional, absolute path)",
    "추가 백업 폴더 (선택, 절대 경로)",
];
#[cfg(windows)]
pub const BACKUP_FOLDER_PLACEHOLDER: Text =
    [r"C:\BoomBackups", r"C:\BoomBackups", r"C:\BoomBackups"];
#[cfg(not(windows))]
pub const BACKUP_FOLDER_PLACEHOLDER: Text = [
    "/home/user/boom-backups",
    "/home/user/boom-backups",
    "/home/user/boom-backups",
];
pub const SAVE_FOLDER: Text = ["Lưu thư mục", "Save folder", "폴더 저장"];
pub const CLEAR_FOLDER: Text = ["Xoá", "Clear", "지우기"];
pub const OPEN_DATA: Text = ["Mở thư mục dữ liệu", "Open data folder", "데이터 폴더 열기"];
pub const DATA_DIR_LABEL: Text = ["Thư mục dữ liệu:", "Data folder:", "데이터 폴더:"];
pub const ROTATE_INVITE: Text = ["Tạo mã mời mới", "Rotate invite", "새 초대 코드 만들기"];
pub const ROTATE_CONFIRM_MSG: Text = [
    "Mã cũ sẽ hết hiệu lực ngay và người đang chơi sẽ bị ngắt kết nối. Xác nhận tạo mã mời mới?",
    "The current invite stops working immediately and connected players will be disconnected. Confirm rotate?",
    "기존 초대 코드는 즉시 만료되며 접속 중인 플레이어가 연결 해제됩니다. 새 코드를 만들까요?",
];
pub const CONFIRM: Text = ["Xác nhận", "Confirm", "확인"];
pub const CANCEL: Text = ["Huỷ", "Cancel", "취소"];
pub const CLOSE_WARN_TITLE: Text = [
    "Server đang chạy — Bạn muốn tắt BoomServer?",
    "Server is running — Stop BoomServer?",
    "서버가 실행 중입니다 — BoomServer를 종료할까요?",
];
pub const CLOSE_WARN_BODY: Text = [
    "Nếu tắt BoomServer, bạn và mọi người sẽ không thể đăng nhập hay chơi ở chế độ Server được nữa. Nếu muốn chơi tiếp chế độ Server sau này, bạn sẽ phải khởi động bật lại BoomServer.",
    "If you stop BoomServer, nobody will be able to log in or play in Server mode until you start BoomServer again.",
    "BoomServer를 종료하면 다시 시작할 때까지 서버 모드로 로그인하거나 플레이할 수 없습니다.",
];
pub const HIDE_TO_TRAY: Text = [
    "Thu nhỏ xuống khay (Giữ Server chạy)",
    "Hide to tray (Keep running)",
    "트레이로 숨기기 (서버 유지)",
];
pub const STOP_AND_EXIT: Text = [
    "Tắt Server & Thoát",
    "Stop Server & Exit",
    "서버 중지 및 종료",
];
pub const TRAY_OPEN: Text = ["Mở BoomServer", "Open BoomServer", "BoomServer 열기"];
pub const TRAY_QUIT: Text = ["Thoát BoomServer", "Quit BoomServer", "BoomServer 종료"];
pub const ROTATING_NOTICE: Text = [
    "Đang tạo mã mời mới và khởi động lại phiên kết nối…",
    "Rotating invite and restarting listeners…",
    "새 초대 코드를 만들고 연결을 재시작하는 중…",
];
pub const INVALID_NAME: Text = [
    "Tên Server không hợp lệ (1–128 ký tự, không để trống).",
    "Invalid server name (1–128 non-empty characters).",
    "서버 이름이 올바르지 않습니다 (1~128자, 공백 불가).",
];
pub const INVALID_FOLDER: Text = [
    "Thư mục sao lưu phải là đường dẫn tuyệt đối đang tồn tại.",
    "Backup folder must be an existing absolute directory path.",
    "백업 폴더는 존재하는 절대 경로여야 합니다.",
];
pub const FOLDER_SAVED: Text = [
    "Đã lưu thư mục sao lưu bổ sung.",
    "Saved extra backup folder.",
    "추가 백업 폴더를 저장했습니다.",
];
pub const FOLDER_CLEARED: Text = [
    "Đã xoá thư mục sao lưu bổ sung (chỉ lưu trong thư mục dữ liệu Server).",
    "Cleared extra backup folder (saving inside Server data folder only).",
    "추가 백업 폴더를 지웠습니다 (서버 데이터 폴더에만 저장).",
];
pub const UNLOCK_SAVED_ON: Text = [
    "Đã bật Unlock All 100% (lưu vào cài đặt & cơ sở dữ liệu).",
    "Enabled Unlock All 100% (saved to settings & database).",
    "Unlock All 100%를 켰습니다 (설정 및 데이터베이스에 저장됨).",
];
pub const UNLOCK_SAVED_OFF: Text = [
    "Đã tắt Unlock All 100% (trở về chế độ cày cuốc chuẩn).",
    "Disabled Unlock All 100% (standard progression mode).",
    "Unlock All 100%를 껐습니다 (기본 성장 모드).",
];
