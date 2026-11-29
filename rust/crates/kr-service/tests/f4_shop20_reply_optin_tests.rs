use kr_service::account_serving::{Config, ProfileMode};
use kr_service::ingame_tls::{
    minimal_f4_mypage69_payload, minimal_f4_shop20_payload, validate_f4_mypage69_request,
    validate_f4_shop20_request,
};
use kr_wire::{
    Width,
    kr00967::f4_shop_mypage::{Stage20, Stage20Layout},
    write_uint,
};
use std::{fs, path::PathBuf};

#[test]
fn shop20_reply_defaults_to_observe_only() {
    let config: Config = serde_json::from_str(
        r#"{
            "database": "/tmp/kr-f4-shop20-default.sqlite",
            "launch_socket": "/tmp/kr-f4-shop20-default.sock",
            "launch_ttl_seconds": 60
        }"#,
    )
    .unwrap();
    assert!(!config.emit_f4_shop_20_reply);
}

fn validation_config(root: &std::path::Path, profile: bool, shop20: bool) -> Config {
    Config {
        backup: None,
        prelogin_tls: None,
        public_launcher: None,
        persist_character: false,
        persist_matches: false,
        database: root.join("accounts.sqlite"),
        launch_socket: root.join("launch.sock"),
        launch_ttl_seconds: 60,
        worker_queue_capacity: 4,
        profile_mode: ProfileMode::Fixed,
        patched_949x_names: false,
        max_sessions: None,
        diagnostic_identity_strings: Default::default(),
        economy_policy: Default::default(),
        shop_catalog: Default::default(),
        economy_profile_path: None,
        f6_events_policy: None,
        f4_extended_policy: None,
        f3_pve_policy: None,
        f7_custom_map_policy: None,
        f5_social_policy: None,
        emit_lucci_135: false,
        emit_f4_profile_23: profile,
        emit_f4_shop_20_reply: shop20,
        project_own291_level: false,
        unlock_all_catalog: false,
        web_shop: None,
    }
}

#[test]
fn shop20_reply_requires_profile23_opt_in() {
    let root = PathBuf::from(format!(
        "/tmp/kr-f4-shop20-validation-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("accounts.sqlite"), []).unwrap();
    let error = validation_config(&root, false, true)
        .validate()
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "emit_f4_shop_20_reply requires emit_f4_profile_23"
    );
    assert!(validation_config(&root, true, false).validate().is_err());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn minimal_shop20_payload_round_trips_with_all_guards() {
    let payload = minimal_f4_shop20_payload(321).unwrap();
    let (decoded, d8ca80_words) = Stage20::decode_with_d8ca80(
        &payload,
        Stage20Layout {
            sub_d95c30: true,
            sub_ca4ce0: true,
            sub_8c8270: true,
            sub_844760: true,
            sub_9c8df0: true,
        },
    )
    .unwrap();
    assert!(d8ca80_words.is_empty());
    assert_eq!(decoded.remain_lucci, 321);
    assert_eq!(decoded.extra_profile.as_ref().unwrap().words, [0; 4]);
    assert_eq!(decoded.sub_ca4ce0, Some((false, 0)));
    assert_eq!(decoded.sub_8c8270, Some(0));
    assert!(
        decoded
            .extra_groups
            .is_some_and(|groups| groups.groups.is_empty())
    );
}

#[test]
fn mypage69_payload_and_validation_are_bounded() {
    let payload = minimal_f4_mypage69_payload().unwrap();
    let mut expected = write_uint(0, Width::U16).unwrap();
    expected.extend(write_uint(0, Width::U8).unwrap());
    expected.extend(write_uint(0, Width::U8).unwrap());
    expected.extend(write_uint(0, Width::U8).unwrap());
    assert_eq!(payload, expected);

    let mut request = write_uint(0, Width::U16).unwrap();
    request.extend(write_uint(1, Width::U8).unwrap());
    request.extend(write_uint(0, Width::U8).unwrap());
    assert_eq!(validate_f4_mypage69_request(&request, 7).unwrap(), 8);
    assert!(validate_f4_mypage69_request(&request, 8).is_err());
    assert!(validate_f4_mypage69_request(&[0], 0).is_err());

    let shop_request = write_uint(1, Width::U8).unwrap();
    assert_eq!(validate_f4_shop20_request(&shop_request, 7).unwrap(), 8);
    assert!(validate_f4_shop20_request(&shop_request, 8).is_err());
    assert!(validate_f4_shop20_request(&[], 0).is_err());
}
