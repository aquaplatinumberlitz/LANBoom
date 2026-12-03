//! Localized strings for LANBoom Setup (`vi` default, `en`, `ko`).
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Vi,
    En,
    Ko,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::Vi, Self::En, Self::Ko];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Vi => "Tiếng Việt",
            Self::En => "English",
            Self::Ko => "한국어",
        }
    }

    pub const fn get(self, key: CopyKey) -> &'static str {
        match (key, self) {
            (CopyKey::Title, Self::Vi) => "Cài đặt LANBoom",
            (CopyKey::Title, Self::En) => "LANBoom Setup",
            (CopyKey::Title, Self::Ko) => "LANBoom 설치",

            (CopyKey::Subtitle, Self::Vi) => {
                "Trình cài đặt sạch cho tài khoản Windows của bạn (không cần quyền Admin)"
            }
            (CopyKey::Subtitle, Self::En) => {
                "Clean per-user Windows installer (no administrator rights needed)"
            }
            (CopyKey::Subtitle, Self::Ko) => "현재 Windows 계정용 간편 설치 (관리자 권한 불필요)",

            (CopyKey::UninstallTitle, Self::Vi) => "Gỡ cài đặt LANBoom",
            (CopyKey::UninstallTitle, Self::En) => "Uninstall LANBoom",
            (CopyKey::UninstallTitle, Self::Ko) => "LANBoom 제거",

            (CopyKey::UninstallServerTitle, Self::Vi) => "Gỡ cài đặt BoomServer",
            (CopyKey::UninstallServerTitle, Self::En) => "Uninstall BoomServer",
            (CopyKey::UninstallServerTitle, Self::Ko) => "BoomServer 제거",

            (CopyKey::MissingPayloadTitle, Self::Vi) => "Chưa giải nén hết gói cài đặt",
            (CopyKey::MissingPayloadTitle, Self::En) => "Extract the full ZIP folder first",
            (CopyKey::MissingPayloadTitle, Self::Ko) => "먼저 ZIP 압축을 모두 풀어 주세요",

            (CopyKey::MissingPayloadBody, Self::Vi) => {
                "Không tìm thấy thư mục dữ liệu LANBoom bên cạnh LANBoom-Setup.exe. Hãy giải nén toàn bộ LANBoom-Windows-Setup.zip ra một thư mục rồi mở lại LANBoom-Setup.exe."
            }
            (CopyKey::MissingPayloadBody, Self::En) => {
                "Could not find the adjacent LANBoom folder next to LANBoom-Setup.exe. Extract the entire LANBoom-Windows-Setup.zip archive to a folder, then run LANBoom-Setup.exe again."
            }
            (CopyKey::MissingPayloadBody, Self::Ko) => {
                "LANBoom-Setup.exe 옆에서 LANBoom 폴더를 찾을 수 없습니다. LANBoom-Windows-Setup.zip 전체의 압축을 한 폴더에 푼 뒤 다시 실행해 주세요."
            }

            (CopyKey::ClientDirLabel, Self::Vi) => "Thư mục cài LANBoom (Client)",
            (CopyKey::ClientDirLabel, Self::En) => "LANBoom install folder (Client)",
            (CopyKey::ClientDirLabel, Self::Ko) => "LANBoom 설치 폴더 (클라이언트)",

            (CopyKey::Browse, Self::Vi) => "Chọn...",
            (CopyKey::Browse, Self::En) => "Browse...",
            (CopyKey::Browse, Self::Ko) => "찾아보기...",

            (CopyKey::DesktopShortcut, Self::Vi) => "Tạo lối tắt trên Màn hình nền (Desktop)",
            (CopyKey::DesktopShortcut, Self::En) => "Create Desktop shortcut",
            (CopyKey::DesktopShortcut, Self::Ko) => "바탕 화면 바로 가기 만들기",

            (CopyKey::StartMenuShortcut, Self::Vi) => "Tạo lối tắt trong Start Menu",
            (CopyKey::StartMenuShortcut, Self::En) => "Create Start Menu shortcut",
            (CopyKey::StartMenuShortcut, Self::Ko) => "시작 메뉴 바로 가기 만들기",

            (CopyKey::ServerOption, Self::Vi) => {
                "Cài thêm BoomServer (tự mở Server S1 cho Windows)"
            }
            (CopyKey::ServerOption, Self::En) => {
                "Also install BoomServer (host your own S1 server on Windows)"
            }
            (CopyKey::ServerOption, Self::Ko) => {
                "BoomServer 함께 설치 (Windows용 S1 서버 직접 열기)"
            }

            (CopyKey::ServerHint, Self::Vi) => {
                "Cài vào thư mục riêng; khi nâng cấp hoặc gỡ LANBoom sẽ không làm mất dữ liệu Server."
            }
            (CopyKey::ServerHint, Self::En) => {
                "Installed in a separate folder; updating or uninstalling LANBoom preserves your Server database."
            }
            (CopyKey::ServerHint, Self::Ko) => {
                "별도 폴더에 설치되며 LANBoom을 업데이트하거나 제거해도 서버 데이터는 유지됩니다."
            }

            (CopyKey::ServerDirLabel, Self::Vi) => "Thư mục cài BoomServer",
            (CopyKey::ServerDirLabel, Self::En) => "BoomServer install folder",
            (CopyKey::ServerDirLabel, Self::Ko) => "BoomServer 설치 폴더",

            (CopyKey::InstallBtn, Self::Vi) => "Cài đặt",
            (CopyKey::InstallBtn, Self::En) => "Install",
            (CopyKey::InstallBtn, Self::Ko) => "설치",

            (CopyKey::CancelBtn, Self::Vi) => "Hủy",
            (CopyKey::CancelBtn, Self::En) => "Cancel",
            (CopyKey::CancelBtn, Self::Ko) => "취소",

            (CopyKey::InstallingTitle, Self::Vi) => "Đang cài đặt và kiểm tra toàn vẹn SHA-256...",
            (CopyKey::InstallingTitle, Self::En) => "Installing and verifying SHA-256 integrity...",
            (CopyKey::InstallingTitle, Self::Ko) => "설치 및 SHA-256 무결성 확인 중...",

            (CopyKey::PhaseCopyClient, Self::Vi) => "Đang chép dữ liệu LANBoom...",
            (CopyKey::PhaseCopyClient, Self::En) => "Copying LANBoom files...",
            (CopyKey::PhaseCopyClient, Self::Ko) => "LANBoom 파일 복사 중...",

            (CopyKey::PhaseVerifyClient, Self::Vi) => "Đang kiểm tra SHA-256 LANBoom...",
            (CopyKey::PhaseVerifyClient, Self::En) => "Verifying LANBoom SHA-256 checksums...",
            (CopyKey::PhaseVerifyClient, Self::Ko) => "LANBoom SHA-256 확인 중...",

            (CopyKey::PhaseCopyServer, Self::Vi) => "Đang chép dữ liệu BoomServer...",
            (CopyKey::PhaseCopyServer, Self::En) => "Copying BoomServer files...",
            (CopyKey::PhaseCopyServer, Self::Ko) => "BoomServer 파일 복사 중...",

            (CopyKey::PhaseVerifyServer, Self::Vi) => "Đang kiểm tra SHA-256 BoomServer...",
            (CopyKey::PhaseVerifyServer, Self::En) => "Verifying BoomServer SHA-256 checksums...",
            (CopyKey::PhaseVerifyServer, Self::Ko) => "BoomServer SHA-256 확인 중...",

            (CopyKey::PhaseFinalize, Self::Vi) => "Đang tạo lối tắt và đăng ký gỡ cài đặt...",
            (CopyKey::PhaseFinalize, Self::En) => "Creating shortcuts and user uninstall entry...",
            (CopyKey::PhaseFinalize, Self::Ko) => "바로 가기 및 제거 정보 등록 중...",

            (CopyKey::DoneTitle, Self::Vi) => "Cài đặt hoàn tất!",
            (CopyKey::DoneTitle, Self::En) => "Installation complete!",
            (CopyKey::DoneTitle, Self::Ko) => "설치 완료!",

            (CopyKey::DoneClientLine, Self::Vi) => "Đã cài LANBoom tại:",
            (CopyKey::DoneClientLine, Self::En) => "LANBoom installed to:",
            (CopyKey::DoneClientLine, Self::Ko) => "LANBoom 설치 위치:",

            (CopyKey::DoneServerLine, Self::Vi) => "Đã cài BoomServer tại:",
            (CopyKey::DoneServerLine, Self::En) => "BoomServer installed to:",
            (CopyKey::DoneServerLine, Self::Ko) => "BoomServer 설치 위치:",

            (CopyKey::DoneVerifiedLine, Self::Vi) => "Mọi file đã qua kiểm tra SHA-256.",
            (CopyKey::DoneVerifiedLine, Self::En) => {
                "Every installed file passed SHA-256 verification."
            }
            (CopyKey::DoneVerifiedLine, Self::Ko) => "모든 파일의 SHA-256 검증을 마쳤습니다.",

            (CopyKey::PlayNowBtn, Self::Vi) => "Chơi ngay",
            (CopyKey::PlayNowBtn, Self::En) => "Play now",
            (CopyKey::PlayNowBtn, Self::Ko) => "지금 플레이",

            (CopyKey::OpenServerBtn, Self::Vi) => "Mở BoomServer",
            (CopyKey::OpenServerBtn, Self::En) => "Open BoomServer",
            (CopyKey::OpenServerBtn, Self::Ko) => "BoomServer 열기",

            (CopyKey::CloseBtn, Self::Vi) => "Đóng",
            (CopyKey::CloseBtn, Self::En) => "Close",
            (CopyKey::CloseBtn, Self::Ko) => "닫기",

            (CopyKey::ErrorTitle, Self::Vi) => "Không thể hoàn tất thao tác",
            (CopyKey::ErrorTitle, Self::En) => "Operation could not complete",
            (CopyKey::ErrorTitle, Self::Ko) => "작업을 완료할 수 없습니다",

            (CopyKey::BackBtn, Self::Vi) => "Quay lại",
            (CopyKey::BackBtn, Self::En) => "Back",
            (CopyKey::BackBtn, Self::Ko) => "뒤로",

            (CopyKey::UninstallClientWarn, Self::Vi) => {
                "Thao tác này sẽ xóa toàn bộ thư mục LANBoom (bao gồm cấu hình client cục bộ), lối tắt và mục gỡ cài đặt của bạn. BoomServer (nếu cài riêng) không bị ảnh hưởng."
            }
            (CopyKey::UninstallClientWarn, Self::En) => {
                "This will remove the LANBoom folder (including local client files), shortcuts, and your per-user uninstall entry. Any separate BoomServer installation will not be touched."
            }
            (CopyKey::UninstallClientWarn, Self::Ko) => {
                "LANBoom 폴더(로컬 클라이언트 파일 포함), 바로 가기 및 제거 항목이 모두 삭제됩니다. 별도로 설치된 BoomServer에는 영향을 주지 않습니다."
            }

            (CopyKey::UninstallServerWarn, Self::Vi) => {
                "Thao tác này sẽ gỡ bỏ chương trình BoomServer, lối tắt và mục gỡ cài đặt cho tài khoản hiện tại."
            }
            (CopyKey::UninstallServerWarn, Self::En) => {
                "This will remove the BoomServer application, shortcuts, and your per-user uninstall entry."
            }
            (CopyKey::UninstallServerWarn, Self::Ko) => {
                "현재 계정의 BoomServer 프로그램, 바로 가기 및 제거 항목을 삭제합니다."
            }

            (CopyKey::KeepServerState, Self::Vi) => {
                "Giữ lại dữ liệu Server (cài đặt, cơ sở dữ liệu và sao lưu)"
            }
            (CopyKey::KeepServerState, Self::En) => {
                "Keep Server data (settings, database and backups)"
            }
            (CopyKey::KeepServerState, Self::Ko) => "서버 데이터(설정, 데이터베이스 및 백업) 유지",

            (CopyKey::UninstallBtn, Self::Vi) => "Gỡ cài đặt",
            (CopyKey::UninstallBtn, Self::En) => "Uninstall",
            (CopyKey::UninstallBtn, Self::Ko) => "제거",

            (CopyKey::UninstallingText, Self::Vi) => "Đang gỡ bỏ tập tin và lối tắt...",
            (CopyKey::UninstallingText, Self::En) => "Removing files and shortcuts...",
            (CopyKey::UninstallingText, Self::Ko) => "파일 및 바로 가기 삭제 중...",

            (CopyKey::UninstallDoneText, Self::Vi) => "Đã gỡ cài đặt sạch sẽ.",
            (CopyKey::UninstallDoneText, Self::En) => "Uninstall completed cleanly.",
            (CopyKey::UninstallDoneText, Self::Ko) => "제거가 완료되었습니다.",

            (CopyKey::ErrAppRunning, Self::Vi) => {
                "Vui lòng đóng LANBoom / BoomServer đang chạy rồi thử lại."
            }
            (CopyKey::ErrAppRunning, Self::En) => {
                "Please close running LANBoom / BoomServer processes before continuing."
            }
            (CopyKey::ErrAppRunning, Self::Ko) => {
                "실행 중인 LANBoom / BoomServer를 종료한 뒤 다시 시도해 주세요."
            }

            (CopyKey::ErrSameDir, Self::Vi) => {
                "Thư mục cài LANBoom và BoomServer phải khác nhau (không lồng vào nhau)."
            }
            (CopyKey::ErrSameDir, Self::En) => {
                "LANBoom and BoomServer folders must be separate and not nested."
            }
            (CopyKey::ErrSameDir, Self::Ko) => {
                "LANBoom 폴더와 BoomServer 폴더는 서로 분리되어야 합니다."
            }

            (CopyKey::ErrEmptyPath, Self::Vi) => "Vui lòng nhập đường dẫn thư mục cài đặt hợp lệ.",
            (CopyKey::ErrEmptyPath, Self::En) => "Please enter a valid destination folder.",
            (CopyKey::ErrEmptyPath, Self::Ko) => "올바른 설치 폴더 경로를 입력해 주세요.",
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyKey {
    Title,
    Subtitle,
    UninstallTitle,
    UninstallServerTitle,
    MissingPayloadTitle,
    MissingPayloadBody,
    ClientDirLabel,
    Browse,
    DesktopShortcut,
    StartMenuShortcut,
    ServerOption,
    ServerHint,
    ServerDirLabel,
    InstallBtn,
    CancelBtn,
    InstallingTitle,
    PhaseCopyClient,
    PhaseVerifyClient,
    PhaseCopyServer,
    PhaseVerifyServer,
    PhaseFinalize,
    DoneTitle,
    DoneClientLine,
    DoneServerLine,
    DoneVerifiedLine,
    PlayNowBtn,
    OpenServerBtn,
    CloseBtn,
    ErrorTitle,
    BackBtn,
    UninstallClientWarn,
    UninstallServerWarn,
    KeepServerState,
    UninstallBtn,
    UninstallingText,
    UninstallDoneText,
    ErrAppRunning,
    ErrSameDir,
    ErrEmptyPath,
}
