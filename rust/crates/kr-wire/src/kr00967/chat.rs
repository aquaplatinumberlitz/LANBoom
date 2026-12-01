/// Literal 949x chat and whisper codecs shared by the normal room and lobby stages.
/// Request18: CRC-verified owner y9/y10 captures, u16 string only (unlike VN).
/// Request22: live r41a capture, `str target, str msg` (`0x00D46F50`).
/// Reply25: KR CChatStage `0x00D42820` (`vtable+0x50` string only, pink `RGB(255,141,248)`).
/// Reply28: KR CChatStage `0x00D41DF0`, string then u8 style0.
use super::{decode_bytes, encode_bytes, put, text949x, uint};
use crate::Width;
use std::io;

// Company policy budgets, not recovered limits of the original KR server/client.
pub const MAX_ROOM_CHAT_BYTES: usize = 192;
pub const MAX_ROOM_CHAT_REPLY_BYTES: usize = 224;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "unsupported normal chat")
}
fn safe_literal(text: &str) -> bool {
    !text.is_empty()
        && !text.chars().any(|character| {
            character.is_control()
                || ('\u{202a}'..='\u{202e}').contains(&character)
                || ('\u{2066}'..='\u{2069}').contains(&character)
        })
}

/// Decode a single strict949x string. No flags, count, claimed sender, routing
/// target, or trailing fields are admitted by this measured KR request branch.
fn chat18(body: &[u8]) -> io::Result<(Vec<u8>, String)> {
    if !(3..=MAX_ROOM_CHAT_BYTES + 2).contains(&body.len()) {
        return Err(invalid());
    }
    let length = uint(&body[..2], Width::U16)? as usize;
    if length + 2 != body.len() {
        return Err(invalid());
    }
    let bytes = decode_bytes(&body[2..])?;
    let text = text949x::decode(&bytes)?;
    if !safe_literal(&text) || text949x::encode(&text)? != bytes {
        return Err(invalid());
    }
    Ok((bytes, text))
}

pub fn room_chat18(body: &[u8]) -> io::Result<String> {
    chat18(body).map(|(_, text)| text)
}

/// Project the existing style-0 reply from the authenticated name and the
/// validated original text bytes, with no conversion of the message itself.
pub fn chat28_from18(name: &str, request: &[u8]) -> io::Result<Vec<u8>> {
    let (text, _) = chat18(request)?;
    let mut literal = text949x::encode_name(name)?;
    literal.extend_from_slice(b" : ");
    literal.extend(text);
    reply28(&literal)
}

/// Builds only literal style0. Service supplies authenticated owner/routing;
/// this encoder never reads sender identity from client text.
pub fn room_chat28_literal(text: &str) -> io::Result<Vec<u8>> {
    if text.len() > MAX_ROOM_CHAT_REPLY_BYTES * 3 || !safe_literal(text) {
        return Err(invalid());
    }
    reply28(&text949x::encode(text)?)
}

fn reply28(bytes: &[u8]) -> io::Result<Vec<u8>> {
    if bytes.len() > MAX_ROOM_CHAT_REPLY_BYTES {
        return Err(invalid());
    }
    let mut body = put(bytes.len() as u64, Width::U16)?;
    body.extend(encode_bytes(bytes)?);
    body.extend(put(0, Width::U8)?);
    Ok(body)
}

/// Decode `C->S 22` lobby whisper (`str target, str message`) with strict 949x validation.
pub fn whisper22(body: &[u8]) -> io::Result<(String, String)> {
    if body.len() < 4 {
        return Err(invalid());
    }
    let target_len = uint(&body[..2], Width::U16)? as usize;
    if !(3..=15).contains(&target_len) || body.len() < 4 + target_len {
        return Err(invalid());
    }
    let target_bytes = decode_bytes(&body[2..2 + target_len])?;
    text949x::validate_name(&target_bytes)?;
    let target = text949x::decode(&target_bytes)?;
    if text949x::encode_name(&target)? != target_bytes {
        return Err(invalid());
    }

    let rest = &body[2 + target_len..];
    let msg_len = uint(&rest[..2], Width::U16)? as usize;
    if !(1..=MAX_ROOM_CHAT_BYTES).contains(&msg_len) || rest.len() != 2 + msg_len {
        return Err(invalid());
    }
    let msg_bytes = decode_bytes(&rest[2..])?;
    let message = text949x::decode(&msg_bytes)?;
    if !safe_literal(&message) || text949x::encode(&message)? != msg_bytes {
        return Err(invalid());
    }
    Ok((target, message))
}

/// Encode `S->C 25` whisper notification (`0x00D42820`): single length-prefixed
/// string with no trailing style byte.
pub fn whisper25_literal(text: &str) -> io::Result<Vec<u8>> {
    if text.len() > MAX_ROOM_CHAT_REPLY_BYTES * 3 || !safe_literal(text) {
        return Err(invalid());
    }
    let bytes = text949x::encode(text)?;
    if bytes.len() > MAX_ROOM_CHAT_REPLY_BYTES {
        return Err(invalid());
    }
    let mut body = put(bytes.len() as u64, Width::U16)?;
    body.extend(encode_bytes(&bytes)?);
    Ok(body)
}

/// Build `(recipient_body, sender_echo_body)` for `S->C 25`.
///
/// Using `" : "` for the recipient matches `sub_1399310` (`strpbrk(text, ", :\t\n")`
/// at `0x017A0848`) so `CA.exe` extracts `sender` and enables reply dropdown selection,
/// while `" << "` keeps `target` selected for the sender.
pub fn whisper25_pair(sender: &str, target: &str, message: &str) -> io::Result<(Vec<u8>, Vec<u8>)> {
    text949x::encode_name(sender)?;
    text949x::encode_name(target)?;
    if !safe_literal(message) {
        return Err(invalid());
    }
    let recipient = whisper25_literal(&format!("{sender} : {message}"))?;
    let sender_echo = whisper25_literal(&format!("{target} << {message}"))?;
    Ok((recipient, sender_echo))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        text.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn independently_captured_kr_requests_are_single_strings() {
        // Owner L1 en05/y9/y10 packet-local frame/sequence/CRC verified.
        // Body hashes and original captures are pinned in M8 chat metadata.
        for (raw, expected) in [
            (
                "a548b6a43acdfa0d3bf651a973faf4ea30f8b6a4014771799b2b2a769c5244eab72a08",
                "Xin chào các bạn 안녕하세요 ạ",
            ),
            (
                "a57571799b2b2a769c522feab72a2b63e3482205e755590d734c7275ef29",
                "안녕하세요 반갑습니다 하세요",
            ),
        ] {
            let body = hex(raw);
            assert_eq!(room_chat18(&body).unwrap(), expected);
            for length in 0..body.len() {
                assert!(room_chat18(&body[..length]).is_err());
            }
            let mut extra = body.clone();
            extra.push(0);
            assert!(room_chat18(&extra).is_err());
            let mut wrong_length = body.clone();
            wrong_length[1] ^= 1;
            assert!(room_chat18(&wrong_length).is_err());
        }
    }

    #[test]
    fn literal_reply_uses_native_byte_count_and_style_zero_without_replacements() {
        let text = "Việt01 : Xin chào 한국";
        let body = room_chat28_literal(text).unwrap();
        let size = uint(&body[..2], Width::U16).unwrap() as usize;
        assert_ne!(size, text.len());
        assert_eq!(body.len(), size + 3);
        assert_eq!(
            text949x::decode(&decode_bytes(&body[2..2 + size]).unwrap()).unwrap(),
            text
        );
        assert_eq!(uint(&body[2 + size..], Width::U8).unwrap(), 0);
        for text in ["", "a\0b", "a\nb", "a\u{202e}b", "a😀b"] {
            assert!(room_chat28_literal(text).is_err());
        }
        assert!(room_chat28_literal(&"ệ".repeat(MAX_ROOM_CHAT_REPLY_BYTES / 2 + 1)).is_err());
    }

    #[test]
    fn whisper22_decodes_live_capture_and_whisper25_pair_encodes_pink_lines() {
        let captured = hex("a56efda53cd6c00018a560e5a33be2feb836e533");
        let (target, msg) = whisper22(&captured).unwrap();
        assert_eq!(target, "CookieB");
        assert_eq!(msg, "whisperhi");

        for cut in 0..captured.len() {
            assert!(whisper22(&captured[..cut]).is_err());
        }
        let mut with_trailing = captured.clone();
        with_trailing.push(0x5a);
        assert!(whisper22(&with_trailing).is_err());

        // Empty message (target = CookieB, msg = "") must fail closed.
        let mut empty_msg = captured[..9].to_vec();
        empty_msg.extend(put(0, Width::U16).unwrap());
        assert!(whisper22(&empty_msg).is_err());

        let (to_target, to_sender) = whisper25_pair("CookieA", "CookieB", "whisperhi").unwrap();
        let t_len = uint(&to_target[..2], Width::U16).unwrap() as usize;
        assert_eq!(to_target.len(), 2 + t_len);
        assert_eq!(
            text949x::decode(&decode_bytes(&to_target[2..]).unwrap()).unwrap(),
            "CookieA : whisperhi"
        );
        let s_len = uint(&to_sender[..2], Width::U16).unwrap() as usize;
        assert_eq!(to_sender.len(), 2 + s_len);
        assert_eq!(
            text949x::decode(&decode_bytes(&to_sender[2..]).unwrap()).unwrap(),
            "CookieB << whisperhi"
        );
    }
}
