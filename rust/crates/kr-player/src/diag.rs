//! Rotating diagnostic log written into the same directory opened by Settings -> Open logs.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const LOG_DIR: &str = "prelogin-logs";
const LOG_FILE: &str = "launcher.log";
const OLD_FILE: &str = "launcher.old.log";
const LOG_LIMIT: u64 = 1024 * 1024;
const MAX_DETAIL: usize = 400;
const SUMMARY_FILE: &str = "support-summary.txt";
const PRELOGIN_LOG: &str = kr_tunnel::prelogin::trace::LOG_NAME;
pub(crate) const PRELOGIN_SLOTS: usize = 4;
const SUMMARY_LINES: usize = 100;
const TAIL_BYTES: u64 = 256 * 1024;

/// Append one privacy-safe diagnostic line to `<state>/prelogin-logs/launcher.log`.
pub(crate) fn record(state: &Path, event: &str, detail: &str) {
    record_with_limit(state, event, detail, LOG_LIMIT);
}

fn record_with_limit(state: &Path, event: &str, detail: &str, limit: u64) {
    let Ok(dir) = log_directory(state) else {
        return;
    };
    let path = dir.join(LOG_FILE);
    if let Ok(meta) = fs::symlink_metadata(&path) {
        if !meta.is_file() || reparse(&meta) {
            return;
        }
        if meta.len() >= limit {
            let old = dir.join(OLD_FILE);
            if fs::symlink_metadata(&old).is_ok_and(|m| !m.is_file() || reparse(&m)) {
                return;
            }
            // Remove any prior backup first because Windows rename fails if destination exists.
            let _ = fs::remove_file(&old);
            let _ = fs::rename(&path, &old);
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(
            file,
            "[{}] {}: {}",
            utc_stamp(),
            sanitize(event),
            sanitize(detail)
        );
    }
}

fn reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

fn log_directory(state: &Path) -> io::Result<PathBuf> {
    let dir = state.join(LOG_DIR);
    fs::create_dir_all(&dir)?;
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.is_dir() || reparse(&meta) {
        return Err(io::Error::other("invalid diagnostic directory"));
    }
    Ok(dir)
}

fn regular_file(path: &Path) -> Option<fs::Metadata> {
    fs::symlink_metadata(path)
        .ok()
        .filter(|meta| meta.is_file() && !reparse(meta))
}

fn log_tail(path: &Path) -> Option<Vec<String>> {
    regular_file(path)?;
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let start = size.saturating_sub(TAIL_BYTES);
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(start)).ok()?;
    file.take(TAIL_BYTES).read_to_end(&mut bytes).ok()?;
    let content = if start == 0 {
        bytes.as_slice()
    } else {
        // The first fragment may begin in the middle of a credential.
        let first_newline = bytes.iter().position(|b| *b == b'\n')?;
        &bytes[first_newline + 1..]
    };
    let view = String::from_utf8_lossy(content);
    let mut lines: Vec<_> = view
        .lines()
        .rev()
        .take(SUMMARY_LINES)
        .map(sanitize)
        .collect();
    lines.reverse();
    Some(lines)
}

/// Write a shareable summary with up to 100 lines per log. Completed
/// prelogin sessions are retained in numbered slots; use the newest slot
/// when no plain prelogin.log is present.
pub(crate) fn write_support_summary(
    state: &Path,
    app_version: &str,
    pkg_prefix: &str,
) -> io::Result<PathBuf> {
    let dir = log_directory(state)?;
    let launcher = log_tail(&dir.join(LOG_FILE));
    let prelogin = log_tail(&dir.join(PRELOGIN_LOG)).or_else(|| {
        (0..PRELOGIN_SLOTS)
            .map(|n| dir.join(format!("prelogin-{n}.log")))
            .filter_map(|path| Some((regular_file(&path)?.modified().ok()?, path)))
            .max()
            .and_then(|(_, path)| log_tail(&path))
    });
    let path = dir.join(SUMMARY_FILE);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let temp = dir.join(format!(".support-{}-{nonce}.tmp", std::process::id()));
    let mut output = File::create_new(&temp)?;
    let written = (|| {
        writeln!(output, "LANBoom {}", sanitize(app_version))?;
        writeln!(output, "Package: {}", sanitize(pkg_prefix))?;
        writeln!(
            output,
            "Platform: {}/{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )?;
        for (name, lines) in [(LOG_FILE, launcher), (PRELOGIN_LOG, prelogin)] {
            writeln!(output, "\n[{name}]")?;
            for line in lines.into_iter().flatten() {
                writeln!(output, "{line}")?;
            }
        }
        Ok::<_, io::Error>(())
    })();
    drop(output);
    let result = written.and_then(|()| fs::rename(&temp, &path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result.map(|()| path)
}

fn starts_ascii(text: &str, prefix: &str) -> bool {
    text.as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn secret_end(text: &str, boundary: bool) -> Option<usize> {
    let url = starts_ascii(text, "#token=") || starts_ascii(text, "?token=");
    let (value, quoted_key) = if url {
        (&text["#token=".len()..], false)
    } else {
        if !boundary {
            return None;
        }
        let key = [
            "password", "recovery", "passwd", "secret", "token", "code", "pwd",
        ]
        .into_iter()
        .find(|key| starts_ascii(text, key))?;
        let after_key = text[key.len()..].trim_start_matches([' ', '\t']);
        if let Some(value) = after_key.strip_prefix('=') {
            (value, false)
        } else {
            // A few error sources use debug/JSON strings with quoted keys.
            let value = after_key
                .strip_prefix('"')?
                .trim_start_matches([' ', '\t'])
                .strip_prefix(':')?;
            (value, true)
        }
    };
    let value = value.trim_start_matches([' ', '\t']);
    let start = text.len() - value.len();
    let eol = value.find(['\r', '\n']).unwrap_or(value.len());
    let quote = value
        .as_bytes()
        .first()
        .copied()
        .filter(|b| matches!(b, b'"' | b'\''));
    if let Some(quote) = quote.filter(|_| quoted_key || url) {
        let mut escaped = false;
        for (index, ch) in value.as_bytes()[1..eol].iter().copied().enumerate() {
            if ch == quote && !escaped {
                return Some(start + index + 2);
            }
            escaped = ch == b'\\' && !escaped;
        }
    } else if url && quote.is_none() {
        // URL values percent-encode whitespace and use '&' as a separator.
        return Some(
            start
                + value
                    .find(['&', '\n', '\r', ' ', '\t', '"', '\''])
                    .unwrap_or(value.len()),
        );
    }
    // A raw key=value field has no reliable delimiter: an actual password can
    // contain spaces or literal quotes. Drop the rest of this line.
    Some(start + eol)
}

fn home_prefix(text: &str) -> Option<(usize, char)> {
    for prefix in ["/home/", "/Users/"] {
        if text.starts_with(prefix) {
            return Some((prefix.len(), '/'));
        }
    }
    if text.as_bytes()[0].is_ascii_alphabetic() {
        for prefix in [r":\\Users\\", r":\Users\", ":/Users/"] {
            if starts_ascii(&text[1..], prefix) {
                return Some((1 + prefix.len(), prefix.chars().last().unwrap()));
            }
        }
    }
    None
}

fn sanitize(detail: &str) -> String {
    let mut cleaned = String::with_capacity(detail.len().min(MAX_DETAIL));
    let mut offset = 0;
    let mut space = false;
    while offset < detail.len() {
        let rest = &detail[offset..];
        let boundary = offset == 0 || !word_byte(detail.as_bytes()[offset - 1]);
        let mut marker = "";
        let (plain, consumed) = if let Some(end) = secret_end(rest, boundary) {
            marker = "<redacted-secret>";
            ("", end)
        } else if let Some((prefix, separator)) = home_prefix(rest) {
            let name = &rest[prefix..];
            let end = name.find([separator, '\r', '\n']).unwrap_or(name.len());
            marker = "<redacted>";
            (&rest[..prefix], prefix + end)
        } else if boundary
            && ["lanboom://", "O1D-", "S1-", "O1-", "PR-", "LAN-", "SV-"]
                .into_iter()
                .any(|p| starts_ascii(rest, p))
        {
            marker = "<redacted-invite>";
            (
                "",
                rest.bytes()
                    .take_while(|b| word_byte(*b) || matches!(*b, b'-' | b':' | b'/'))
                    .count(),
            )
        } else {
            let hex_len = if boundary {
                rest.bytes().take_while(u8::is_ascii_hexdigit).count()
            } else {
                0
            };
            if (32..=128).contains(&hex_len)
                && rest.as_bytes().get(hex_len).is_none_or(|b| !word_byte(*b))
            {
                marker = "<redacted-hex>";
                ("", hex_len)
            } else {
                let ch = rest.chars().next().expect("nonempty detail");
                if ch.is_whitespace() || ch.is_control() {
                    offset += ch.len_utf8();
                    space = !cleaned.is_empty();
                    continue;
                }
                (&rest[..ch.len_utf8()], ch.len_utf8())
            }
        };
        if cleaned.len() + usize::from(space) + plain.len() + marker.len() > MAX_DETAIL {
            cleaned.push('…');
            break;
        }
        if space {
            cleaned.push(' ');
            space = false;
        }
        cleaned.push_str(plain);
        cleaned.push_str(marker);
        offset += consumed;
    }
    cleaned
}

fn utc_stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}Z")
}

// Howard Hinnant's civil-from-days algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_invites_and_flattens_newlines() {
        let out = sanitize(
            "connect failed\nfor S1-secretcode and (O1-roomcode), room=O1D-other pr=PR-7K9P-2M4X lan=LAN-1234-5678-9ABC sv=SV-ABCD-EFGH-JKLM uri=lanboom://join/PR-7K9P-2M4X\tok",
        );
        assert_eq!(
            out,
            "connect failed for <redacted-invite> and (<redacted-invite>), room=<redacted-invite> pr=<redacted-invite> lan=<redacted-invite> sv=<redacted-invite> uri=<redacted-invite> ok"
        );
    }

    #[test]
    fn redacts_secret_values_in_urls_and_key_value_fields() {
        assert_eq!(
            sanitize("open http://127.0.0.1/#ToKeN=hidden&view=shop"),
            "open http://127.0.0.1/<redacted-secret>&view=shop"
        );
        for key in [
            "token", "PASSWORD", "passwd", "pwd", "secret", "code", "recovery",
        ] {
            assert_eq!(
                sanitize(&format!("event {key}=my secret & value")),
                "event <redacted-secret>"
            );
        }
        assert_eq!(
            sanitize(r#"PASSWORD="literal quotes" with spaces"#),
            "<redacted-secret>"
        );
        assert_eq!(
            sanitize(r#"{"password":"a \"quoted\" password","ready":1}"#),
            r#"{"<redacted-secret>,"ready":1}"#
        );
        assert_eq!(
            sanitize(&format!("recovery={}", "Ab".repeat(32))),
            "<redacted-secret>"
        );
    }

    #[test]
    fn redacts_standalone_hex_and_home_directory_names() {
        for n in [32, 64, 128] {
            let hex = "a".repeat(n);
            assert_eq!(
                sanitize(&format!("{hex} sha={hex} /files/{hex}.log")),
                "<redacted-hex> sha=<redacted-hex> /files/<redacted-hex>.log"
            );
        }
        assert_eq!(
            sanitize(
                r#"/home/alice/game /Users/Jane Doe/game "C:\Users\Nguyen Van A\LANBoom\CA.exe""#
            ),
            r#"/home/<redacted>/game /Users/<redacted>/game "C:\Users\<redacted>\LANBoom\CA.exe""#
        );
        assert_eq!(
            sanitize(r"D:\\Users\\Nguyễn Văn A\\game"),
            r"D:\\Users\\<redacted>\\game"
        );
    }

    #[test]
    fn support_summary_keeps_recent_redacted_lines_from_both_logs() {
        let root = std::env::temp_dir().join(format!(
            "kr-player-summary-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let dir = root.join(LOG_DIR);
        fs::create_dir_all(&dir).unwrap();
        let mut launcher = File::create(dir.join(LOG_FILE)).unwrap();
        for n in 0..105 {
            writeln!(launcher, "launcher-line={n:03}").unwrap();
        }
        writeln!(launcher, "PASSWORD=missing from summary").unwrap();
        drop(launcher);
        fs::write(
            dir.join(PRELOGIN_LOG),
            "login http://game/#token=do-not-share\n",
        )
        .unwrap();
        let path = write_support_summary(&root, "1.2.3", "12345678").unwrap();
        assert_eq!(path, dir.join(SUMMARY_FILE));
        let summary = fs::read_to_string(&path).unwrap();
        assert!(summary.contains("LANBoom 1.2.3\nPackage: 12345678"));
        assert!(summary.contains(&format!(
            "Platform: {}/{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )));
        assert_eq!(summary.matches("launcher-line=").count(), 99);
        assert!(!summary.contains("launcher-line=005"));
        assert!(summary.contains("launcher-line=006"));
        assert!(summary.contains("launcher-line=104\n<redacted-secret>"));
        assert!(summary.contains("login http://game/<redacted-secret>"));
        assert!(!summary.contains("missing from summary"));
        assert!(!summary.contains("do-not-share"));

        fs::remove_file(dir.join(PRELOGIN_LOG)).unwrap();
        #[cfg(unix)]
        {
            let outside = root.join("outside.log");
            fs::write(&outside, "unrelated content").unwrap();
            std::os::unix::fs::symlink(outside, dir.join(PRELOGIN_LOG)).unwrap();
        }
        fs::write(dir.join("prelogin-0.log"), "completed session O1D-hidden\n").unwrap();
        write_support_summary(&root, "1.2.3", "12345678").unwrap();
        let summary = fs::read_to_string(path).unwrap();
        assert!(summary.contains("completed session <redacted-invite>"));
        assert!(!summary.contains("unrelated content"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rotates_launcher_log_at_limit() {
        let root = std::env::temp_dir().join(format!(
            "kr-player-diag-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&root).unwrap();
        record_with_limit(&root, "first", "alpha", 128);
        record_with_limit(&root, "second", &"x".repeat(120), 128);
        record_with_limit(&root, "third", "beta", 128);
        let dir = root.join(LOG_DIR);
        let current = fs::read_to_string(dir.join(LOG_FILE)).unwrap();
        let old = fs::read_to_string(dir.join(OLD_FILE)).unwrap();
        assert!(current.contains("third: beta"));
        assert!(old.contains("second:"));
        fs::remove_dir_all(root).unwrap();
    }
}
