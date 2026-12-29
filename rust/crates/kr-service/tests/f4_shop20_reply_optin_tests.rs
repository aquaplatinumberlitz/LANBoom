use kr_service::{
    account_serving::{Config, ProfileMode},
    ingame_tls::{
        catalog_ready_f4_shop20_payload, catalog_ready_f4_shop20_payload_with,
        minimal_f4_mypage69_payload, minimal_f4_shop20_payload, validate_f4_mypage69_request,
        validate_f4_shop20_request,
    },
    platform::provision_private_dir,
};
use kr_wire::{
    Width,
    kr00967::f4_shop_mypage::{
        KR00967_FXSTOCK_STREAM_CHECKSUMS, KR00967_PACKAGEMAP_STREAM_CHECKSUM, Stage20,
        Stage20Layout, adler32_seed0,
    },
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
    assert!(!config.allow_f4_shop_521_746);
    assert!(config.f4_shop_ssi1_dir.is_none());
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
        equipment_rules_path: None,
        f6_events_policy: None,
        f4_extended_policy: None,
        f3_pve_policy: None,
        f7_custom_map_policy: None,
        f5_social_policy: None,
        emit_lucci_135: false,
        emit_f4_profile_23: profile,
        emit_f4_shop_20_reply: shop20,
        allow_f4_shop_521_746: false,
        f4_shop_ssi1_dir: None,
        enable_b4_live_probe: false,
        project_own291_level: false,
        unlock_all_catalog: false,
        player_full_game_mode: false,
        web_shop: None,
    }
}

fn validation_root(label: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("kr-f4-{label}-validation-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    provision_private_dir(&root).unwrap();
    let database = root.join("accounts.sqlite");
    fs::write(&database, []).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&database, fs::Permissions::from_mode(0o600)).unwrap();
    }
    root
}

#[test]
fn shop20_reply_requires_profile23_opt_in() {
    let root = validation_root("shop20");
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
fn shop_followups_require_both_shop20_and_profile23_opt_ins() {
    let root = validation_root("shop-followups");
    let required = "allow_f4_shop_521_746 requires emit_f4_shop_20_reply and emit_f4_profile_23";
    for (profile, shop20) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut config = validation_config(&root, profile, shop20);
        config.profile_mode = ProfileMode::DatabaseZero;
        config.allow_f4_shop_521_746 = true;
        let result = config.validate().map_err(|error| error.to_string());
        if profile && shop20 {
            assert_eq!(result, Ok(()));
        } else {
            assert_eq!(
                result.unwrap_err(),
                required,
                "profile={profile} shop20={shop20}",
            );
        }
    }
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

#[test]
fn catalog_ready_shop20_payload_carries_local_stream_checksums() {
    let payload = catalog_ready_f4_shop20_payload(321).unwrap();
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
    assert_eq!(d8ca80_words, KR00967_FXSTOCK_STREAM_CHECKSUMS);
    assert_eq!(decoded.words, [0, KR00967_PACKAGEMAP_STREAM_CHECKSUM]);
    assert_eq!(decoded.remain_lucci, 321);
}

fn synthetic_ssi1(inner: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(13 + inner.len());
    out.extend_from_slice(b"ssi1");
    out.extend_from_slice(&[0; 4]);
    out.push(0x18);
    out.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    out.extend_from_slice(inner);
    let file_crc = adler32_seed0(&out[8..]);
    out[4..8].copy_from_slice(&file_crc.to_le_bytes());
    out
}

#[test]
fn shop_ssi1_dir_requires_shop_521_746_and_validates_files() {
    let root = validation_root("shop-ssi1");
    let ssi1_dir = root.join("ssi1");
    fs::create_dir_all(&ssi1_dir).unwrap();

    let mut without_flag = validation_config(&root, true, true);
    without_flag.profile_mode = ProfileMode::DatabaseZero;
    without_flag.f4_shop_ssi1_dir = Some(ssi1_dir.clone());
    assert_eq!(
        without_flag.validate().unwrap_err().to_string(),
        "f4_shop_ssi1_dir requires allow_f4_shop_521_746"
    );

    let mut cfg = validation_config(&root, true, true);
    cfg.profile_mode = ProfileMode::DatabaseZero;
    cfg.allow_f4_shop_521_746 = true;
    cfg.f4_shop_ssi1_dir = Some(ssi1_dir.clone());
    assert_eq!(
        cfg.validate().unwrap_err().to_string(),
        "f4_shop_ssi1_dir missing fxstock0.ini"
    );

    fs::write(
        ssi1_dir.join("fxstock0.ini"),
        synthetic_ssi1(&[0, 0, 0, 0, 0]),
    )
    .unwrap();
    fs::write(
        ssi1_dir.join("fxstock1.ini"),
        synthetic_ssi1(&[0, 0, 0, 0, 0]),
    )
    .unwrap();
    fs::write(ssi1_dir.join("packagemap.ini"), synthetic_ssi1(&[0, 0, 0])).unwrap();
    fs::write(
        ssi1_dir.join("shop_categories.ini"),
        "# localized categories\n0\t0\t4665617475726564\n0\t1\t4665617475726564\n",
    )
    .unwrap();
    assert!(cfg.validate().is_ok());

    fs::write(ssi1_dir.join("shop_categories.ini"), "0\t0\tzz\n").unwrap();
    assert!(cfg.validate().is_err());
    fs::remove_file(ssi1_dir.join("shop_categories.ini")).unwrap();
    assert!(cfg.validate().is_ok());

    let mut corrupt = synthetic_ssi1(&[0, 0, 0, 0, 0]);
    corrupt[4] ^= 0x01;
    fs::write(ssi1_dir.join("fxstock0.ini"), corrupt).unwrap();
    assert!(cfg.validate().is_err());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn catalog_ready_shop20_payload_with_carries_dynamic_checksums() {
    let fx = [0x541b_11e8, 0x3405_0927];
    let payload = catalog_ready_f4_shop20_payload_with(999, 0x1122_3344, 0x5566_7788, &fx).unwrap();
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
    assert_eq!(d8ca80_words, fx);
    assert_eq!(decoded.words, [0x1122_3344, 0x5566_7788]);
    assert_eq!(decoded.remain_lucci, 999);
}
