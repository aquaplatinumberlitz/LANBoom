use kr_service::{
    ingame_tls::NoticeLocale,
    self_host::{Prepared, Settings},
};
use kr_wire::{Width, kr00967, read_uint};
use std::path::Path;

#[test]
fn s1_preparation_keeps_legacy_settings_and_accepts_package_stdout() {
    let settings: Settings = serde_json::from_str(r#"{"name":"Boom Club"}"#).unwrap();
    settings.validate().unwrap();
    assert!(settings.game.is_none());

    // PR #1036 keeps the S1 stdout shape for every pack scope: the manifest
    // carries the scope, and the generated runtime carries unlock_all_catalog.
    let output = r#"{"runtime":"runs/42/config.json","out":"runs/42/service"}"#;
    let prepared: Prepared = serde_json::from_str(output).unwrap();
    assert_eq!(prepared.runtime, Path::new("runs/42/config.json"));
    assert_eq!(prepared.out, Path::new("runs/42/service"));
    assert!(prepared.web_shop_url.is_none());

    let mut output: serde_json::Value = serde_json::from_str(output).unwrap();
    output["web_shop_url"] = "http://127.0.0.1:8000/".into();
    let prepared: Prepared = serde_json::from_value(output).unwrap();
    assert_eq!(
        prepared.web_shop_url.as_deref(),
        Some("http://127.0.0.1:8000/")
    );
}

#[test]
fn offline_notices_round_trip_as_style_zero_949x_with_the_original_target_name() {
    let target = "Việt한국";
    // Independently pinned 949x extension bytes for ệ and CP949 bytes for 한국.
    let encoded_target = b"Vi\xd2\x84t\xc7\xd1\xb1\xb9";
    for (locale, expected) in [
        (NoticeLocale::En, "[Whisper] Việt한국 is not in lobby"),
        (NoticeLocale::Vi, "[Thì thầm] Việt한국 không có trong sảnh"),
        (NoticeLocale::Ko, "[귓속말] Việt한국 님이 대기실에 없습니다"),
    ] {
        let body = locale.whisper_target_offline(target).unwrap();
        let len = read_uint(&body[..2], Width::U16).unwrap() as usize;
        assert_eq!(body.len(), 3 + len);
        let bytes = kr00967::decode_bytes(&body[2..2 + len]).unwrap();
        assert!(
            bytes
                .windows(encoded_target.len())
                .any(|b| b == encoded_target)
        );
        assert_eq!(kr00967::text949x::decode(&bytes).unwrap(), expected);
        assert_eq!(read_uint(&body[2 + len..], Width::U8).unwrap(), 0);
    }
}
