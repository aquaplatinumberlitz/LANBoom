//! Strict text boundary for the owner's patched 949x clients, version 1.
//! CP949 plus the append-only extension in tools/l10n_949x.py. This is not UTF-8
//! on the game wire and does not assert support in an unpatched KR executable.
use encoding_rs::EUC_KR;
use std::io;

#[path = "text949x_table.rs"]
mod table;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "unsupported 949x text")
}
fn trail(index: usize) -> u8 {
    match index {
        0..26 => b'A' + index as u8,
        26..52 => b'a' + (index - 26) as u8,
        _ => 0x81 + (index - 52) as u8,
    }
}
fn extension_index(lead: u8, byte: u8) -> Option<usize> {
    if !(0xc7..=0xfe).contains(&lead) {
        return None;
    }
    let position = match byte {
        b'A'..=b'Z' => usize::from(byte - b'A'),
        b'a'..=b'z' => 26 + usize::from(byte - b'a'),
        0x81..=0xa0 => 52 + usize::from(byte - 0x81),
        _ => return None,
    };
    Some(usize::from(lead - 0xc7) * 84 + position).filter(|index| *index < table::EXT.len())
}

/// No replacement characters, lossy truncation, or Unicode normalization.
pub fn encode(text: &str) -> io::Result<Vec<u8>> {
    let mut output = Vec::with_capacity(text.len());
    for character in text.chars() {
        if character.is_ascii() {
            output.push(character as u8);
        } else if let Ok(index) = table::EXT.binary_search(&character) {
            output.extend([0xc7 + (index / 84) as u8, trail(index % 84)]);
        } else {
            let mut buffer = [0; 4];
            let text = character.encode_utf8(&mut buffer);
            let (bytes, _, errors) = EUC_KR.encode(text);
            if errors || bytes.len() != 2 {
                return Err(invalid());
            }
            output.extend_from_slice(&bytes);
        }
    }
    Ok(output)
}

pub fn decode(bytes: &[u8]) -> io::Result<String> {
    let mut output = String::with_capacity(bytes.len());
    let mut position = 0;
    while position < bytes.len() {
        let lead = bytes[position];
        if lead < 0x80 {
            output.push(char::from(lead));
            position += 1;
        } else {
            let pair = bytes.get(position..position + 2).ok_or_else(invalid)?;
            if let Some(index) = extension_index(lead, pair[1]) {
                output.push(table::EXT[index]);
            } else {
                let text = EUC_KR
                    .decode_without_bom_handling_and_without_replacement(pair)
                    .ok_or_else(invalid)?;
                // WHATWG compatibility aliases must not introduce a second
                // byte spelling of an account name or accept UTF-8 by accident.
                if encode(&text)? != pair {
                    return Err(invalid());
                }
                output.push_str(&text);
            }
            position += 2;
        }
    }
    Ok(output)
}

/// Company account policy, bounded in native bytes rather than UTF-8 bytes.
/// Combining accents can follow a letter/digit; whitespace/control/bidi and
/// unrepresentable characters cannot become a player name.
pub fn encode_name(name: &str) -> io::Result<Vec<u8>> {
    // Representable characters are BMP and need at most three UTF-8 bytes;
    // this cheap bound precedes conversion/allocation for untrusted input.
    if name.is_empty() || name.len() > 45 {
        return Err(invalid());
    }
    let mut base = false;
    for character in name.chars() {
        if character.is_alphanumeric() || character == '_' {
            base = true;
        } else if !base || !('\u{0300}'..='\u{036f}').contains(&character) {
            return Err(invalid());
        }
    }
    let bytes = encode(name)?;
    if !(3..=15).contains(&bytes.len()) {
        return Err(invalid());
    }
    Ok(bytes)
}

pub fn validate_name(bytes: &[u8]) -> io::Result<()> {
    if !(3..=15).contains(&bytes.len()) || encode_name(&decode(bytes)?)? != bytes {
        return Err(invalid());
    }
    Ok(())
}

const fn ascii_glyph_px(byte: u8) -> usize {
    match byte {
        b'W' | b'M' | b'@' | b'%' | b'#' | b'&' => 10,
        b'A'..=b'Z' | b'0'..=b'9' | b'w' | b'm' => 8,
        b'i' | b'l' | b'!' | b'.' | b',' | b' ' | b':' | b';' | b'\'' | b'|' => 4,
        _ => 7,
    }
}

/// Clamp raw `949x` bytes to fit inside a `CA.exe` `CTextBox` / `CEdit` box without
/// splitting a 2-byte `949x` lead+trail sequence or spilling vertically/horizontally.
/// Appends `"..."` cleanly when input exceeds the box capacity.
pub fn clamp_949x_box_bytes(
    bytes: &[u8],
    box_width_px: usize,
    max_lines: usize,
    max_bytes: usize,
) -> Vec<u8> {
    if box_width_px == 0 || max_lines == 0 || max_bytes == 0 || bytes.is_empty() {
        return Vec::new();
    }
    let clamp_pass = |last_line_reserve_px: usize, limit_bytes: usize| -> (Vec<u8>, bool, bool) {
        let mut out = Vec::with_capacity(bytes.len().min(limit_bytes));
        let mut line_idx = 0usize;
        let mut line_px = 0usize;
        let mut pos = 0usize;
        let mut truncated = false;
        let mut cut_mid_word = false;
        while pos < bytes.len() {
            let cur_limit_px = if line_idx + 1 == max_lines {
                box_width_px.saturating_sub(last_line_reserve_px)
            } else {
                box_width_px
            };
            let lead = bytes[pos];
            if lead < 0x80 {
                pos += 1;
                if lead == b'\r' {
                    continue;
                }
                if lead == b'\n' {
                    if max_lines == 1 {
                        if line_px > 0 && out.last() != Some(&b' ') {
                            if out.len() + 1 > limit_bytes || line_px + 4 > cur_limit_px {
                                truncated = true;
                                break;
                            }
                            out.push(b' ');
                            line_px += 4;
                        }
                    } else {
                        if line_idx + 1 >= max_lines || out.len() + 1 > limit_bytes {
                            truncated = pos < bytes.len();
                            break;
                        }
                        out.push(b'\n');
                        line_idx += 1;
                        line_px = 0;
                    }
                    continue;
                }
                let ch = if lead == b'\t' {
                    b' '
                } else if !(0x20..=0x7e).contains(&lead) {
                    continue;
                } else {
                    lead
                };
                if out.len() + 1 > limit_bytes {
                    truncated = true;
                    cut_mid_word = ch != b' ' && !matches!(out.last(), None | Some(b' ' | b'\n'));
                    break;
                }
                let gpx = ascii_glyph_px(ch);
                if line_px + gpx > cur_limit_px {
                    if line_idx + 1 >= max_lines {
                        truncated = true;
                        cut_mid_word =
                            ch != b' ' && !matches!(out.last(), None | Some(b' ' | b'\n'));
                        break;
                    }
                    line_idx += 1;
                    line_px = gpx;
                } else {
                    line_px += gpx;
                }
                out.push(ch);
            } else {
                let Some(&trail_byte) = bytes.get(pos + 1) else {
                    break;
                };
                pos += 2;
                if trail_byte < 0x41 || trail_byte == 0x7f || trail_byte == 0xff {
                    continue;
                }
                if out.len() + 2 > limit_bytes {
                    truncated = true;
                    cut_mid_word = !matches!(out.last(), None | Some(b' ' | b'\n'));
                    break;
                }
                let gpx = 11usize;
                if line_px + gpx > cur_limit_px {
                    if line_idx + 1 >= max_lines {
                        truncated = true;
                        cut_mid_word = !matches!(out.last(), None | Some(b' ' | b'\n'));
                        break;
                    }
                    line_idx += 1;
                    line_px = gpx;
                } else {
                    line_px += gpx;
                }
                out.push(lead);
                out.push(trail_byte);
            }
        }
        while matches!(out.last(), Some(b'\n' | b' ')) {
            out.pop();
        }
        (out, truncated, cut_mid_word)
    };

    let (direct, truncated, _) = clamp_pass(0, max_bytes);
    if !truncated || box_width_px <= 16 || max_bytes <= 3 {
        return direct;
    }
    let (mut head, _, cut_mid_word) = clamp_pass(14, max_bytes - 3);
    if cut_mid_word
        && let Some(sp_pos) = head.iter().rposition(|&b| b == b' ')
        && head.len() - sp_pos <= 7
        && !head[sp_pos..].contains(&b'\n')
        && sp_pos >= 8
    {
        head.truncate(sp_pos);
    }
    while matches!(head.last(), Some(b'\n' | b' ')) {
        head.pop();
    }
    head.extend_from_slice(b"...");
    head
}

/// Clamp a UTF-8 string that will be encoded as `949x` on the wire so it fits inside a
/// `CA.exe` UI box (`box_width_px` × `max_lines`, bounded by `max_949x_bytes`).
pub fn clamp_utf8_box_text(
    text: &str,
    box_width_px: usize,
    max_lines: usize,
    max_949x_bytes: usize,
    ellipsis_if_single_line: bool,
) -> String {
    if box_width_px == 0 || max_lines == 0 || max_949x_bytes == 0 || text.is_empty() {
        return String::new();
    }
    let clamp_inner = |last_line_reserve_px: usize, limit_bytes: usize| -> (String, bool) {
        let mut out = String::with_capacity(text.len().min(limit_bytes * 2));
        let mut line_idx = 0usize;
        let mut line_px = 0usize;
        let mut wire_bytes = 0usize;
        let mut truncated = false;
        let mut chars = text.chars().peekable();
        while let Some(raw_ch) = chars.next() {
            let cur_limit_px = if line_idx + 1 == max_lines {
                box_width_px.saturating_sub(last_line_reserve_px)
            } else {
                box_width_px
            };
            if raw_ch == '\r' {
                continue;
            }
            if raw_ch == '\n' {
                if max_lines == 1 {
                    if line_px > 0 && !out.ends_with(' ') {
                        if wire_bytes + 1 > limit_bytes || line_px + 4 > cur_limit_px {
                            truncated = true;
                            break;
                        }
                        out.push(' ');
                        wire_bytes += 1;
                        line_px += 4;
                    }
                } else {
                    if line_idx + 1 >= max_lines || wire_bytes + 1 > limit_bytes {
                        truncated = chars.peek().is_some();
                        break;
                    }
                    out.push('\n');
                    wire_bytes += 1;
                    line_idx += 1;
                    line_px = 0;
                }
                continue;
            }
            let ch = if raw_ch == '\t' {
                ' '
            } else if raw_ch.is_control() {
                continue;
            } else {
                raw_ch
            };
            let (cost, gpx) = if ch.is_ascii() {
                (1usize, ascii_glyph_px(ch as u8))
            } else {
                (2usize, 11usize)
            };
            if wire_bytes + cost > limit_bytes {
                truncated = true;
                break;
            }
            if line_px + gpx > cur_limit_px {
                if line_idx + 1 >= max_lines {
                    truncated = true;
                    break;
                }
                line_idx += 1;
                line_px = gpx;
            } else {
                line_px += gpx;
            }
            out.push(ch);
            wire_bytes += cost;
        }
        let cleaned = out.trim_end_matches(['\n', ' ']).to_string();
        (cleaned, truncated)
    };

    let (direct, truncated) = clamp_inner(0, max_949x_bytes);
    if !truncated || !ellipsis_if_single_line {
        return direct;
    }
    if box_width_px <= 16 || max_949x_bytes <= 3 {
        return direct;
    }
    let (mut head, _) = clamp_inner(14, max_949x_bytes - 3);
    if let Some(sp_idx) = head.rfind(' ')
        && head.len() - sp_idx <= 8
        && !head[sp_idx..].contains('\n')
        && sp_idx >= 8
    {
        head.truncate(sp_idx);
    }
    head = head.trim_end_matches(['\n', ' ']).to_string();
    head.push_str("...");
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_reference_vectors_and_byte_bounds() {
        // Independent vectors from Python's cp949 plus owner VERSION=1 table.
        let cases: &[(&str, &[u8])] = &[
            ("KRLocal", b"KRLocal"),
            ("한국", &[0xc7, 0xd1, 0xb1, 0xb9]),
            ("Việt", &[0x56, 0x69, 0xd2, 0x84, 0x74]),
        ];
        for (text, expected) in cases {
            assert_eq!(encode(text).unwrap(), *expected);
            assert_eq!(decode(expected).unwrap(), *text);
            assert_eq!(encode_name(text).unwrap(), *expected);
        }
        assert!(encode_name("ệ".repeat(7).as_str()).is_ok());
        assert!(encode_name("ệ".repeat(8).as_str()).is_err());
        for bad in [
            "",
            "ab",
            "a b",
            "a\0b",
            "a\nb",
            "a\u{202e}b",
            "a😀b",
            "\u{0301}abc",
        ] {
            assert!(encode_name(bad).is_err(), "{bad:?}");
        }
        assert!(encode_name("Vie\u{0323}t").is_ok());
        for bytes in [
            &[0xff][..],
            &[0xc7],
            &[0x80, 0x41],
            &[0xc7, 0x20],
            &[0xfe, 0xa0],
        ] {
            assert!(decode(bytes).is_err(), "{bytes:?}");
        }
    }

    #[test]
    fn all_extension_slots_roundtrip_without_cp949_collisions() {
        assert!(table::EXT.windows(2).all(|pair| pair[0] < pair[1]));
        for (index, character) in table::EXT.iter().enumerate() {
            let bytes = [0xc7 + (index / 84) as u8, trail(index % 84)];
            assert_eq!(encode(&character.to_string()).unwrap(), bytes);
            assert_eq!(decode(&bytes).unwrap(), character.to_string());
            assert!(
                EUC_KR
                    .decode_without_bom_handling_and_without_replacement(&bytes)
                    .is_none()
            );
        }
    }

    #[test]
    fn independent_full_python_oracle_when_requested() {
        let Some(path) = std::env::var_os("KR_TEXT949X_ORACLE") else {
            return;
        };
        let raw = std::fs::read(path).unwrap();
        assert_eq!(raw.len() % 6, 0);
        assert!(raw.len() / 6 > 19000);
        for row in raw.as_chunks::<6>().0 {
            let character =
                char::from_u32(u32::from_le_bytes(row[..4].try_into().unwrap())).unwrap();
            let expected = if row[5] == 0 { &row[4..5] } else { &row[4..6] };
            assert_eq!(
                encode(&character.to_string()).unwrap(),
                expected,
                "U+{:04x}",
                character as u32
            );
            assert_eq!(decode(expected).unwrap(), character.to_string());
        }
    }

    #[test]
    fn ui_box_clamp_preserves_949x_pairs_and_caps_visual_lines() {
        let mut viet = encode(&"Việt ".repeat(30)).unwrap();
        viet.push(0xd2); // orphan lead byte at tail must be dropped
        let clamped = clamp_949x_box_bytes(&viet, 172, 3, 120);
        assert!(clamped.len() <= 120);
        let decoded = decode(&clamped).expect("949x pair boundary must stay valid");
        assert!(decoded.starts_with("Việt"));

        // Wide unbroken 'W' (10px each): 17 per 172px line on lines 1..2 + 15 + "..." on line 3 = 52 bytes
        let w_spam = vec![b'W'; 200];
        let clamped_w = clamp_949x_box_bytes(&w_spam, 172, 3, 120);
        assert!(clamped_w.ends_with(b"..."));
        assert!(clamped_w.len() <= 53);

        // Explicit newlines stop at max_lines = 3 with clean ellipsis
        let lines = b"dong 1\ndong 2\ndong 3\ndong 4\ndong 5";
        assert_eq!(
            clamp_949x_box_bytes(lines, 172, 3, 120),
            b"dong 1\ndong 2\ndong 3..."
        );

        // Single-line notice title appends ellipsis and stays <= 40 949x bytes
        let long_title = "Thông báo sự kiện giải đấu Boom Online mùa hè 2026 rất dài";
        let short_title = clamp_utf8_box_text(long_title, 220, 1, 40, true);
        assert!(short_title.ends_with("..."));
        assert!(encode(&short_title).unwrap().len() <= 40);
    }
}
