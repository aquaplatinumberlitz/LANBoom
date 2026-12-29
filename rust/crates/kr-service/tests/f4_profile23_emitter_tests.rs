use kr_service::account_serving::{Config, ProfileMode};
use kr_wire::Width;
use std::{fs, path::PathBuf};

#[test]
fn profile23_empty_has_the_kr_typed_zero_record_layout() {
    let mut body = kr_wire::write_uint(0, Width::U8).unwrap();
    body.extend(kr_wire::write_uint(0, Width::U8).unwrap());
    body.extend(kr_wire::write_uint(0, Width::U32).unwrap());
    assert_eq!(body.len(), 6);
    assert_eq!(body, [0x5a, 0x5a, 0x96, 0xca, 0x53, 0x95]);
}

fn config(root: &std::path::Path, mode: ProfileMode, emit: bool) -> Config {
    let key = root.join("key.der");
    fs::write(&key, [0x5a; 32]).unwrap();
    let mut permissions = fs::metadata(&key).unwrap().permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(0o600);
        fs::set_permissions(&key, permissions).unwrap();
    }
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
        profile_mode: mode,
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
        emit_f4_profile_23: emit,
        emit_f4_shop_20_reply: false,
        allow_f4_shop_521_746: false,
        f4_shop_ssi1_dir: None,
        enable_b4_live_probe: false,
        project_own291_level: false,
        unlock_all_catalog: false,
        player_full_game_mode: false,
        web_shop: None,
    }
}

#[test]
fn profile23_emission_is_fail_closed_to_database_zero_profiles() {
    let root = PathBuf::from(format!("/tmp/kr-f4-profile23-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let mut root_permissions = fs::metadata(&root).unwrap().permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        root_permissions.set_mode(0o700);
        fs::set_permissions(&root, root_permissions).unwrap();
    }
    fs::write(root.join("accounts.sqlite"), []).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let database = root.join("accounts.sqlite");
        let mut permissions = fs::metadata(&database).unwrap().permissions();
        permissions.set_mode(0o600);
        fs::set_permissions(database, permissions).unwrap();
    }
    assert_eq!(
        config(&root, ProfileMode::Fixed, false)
            .validate()
            .map_err(|e| e.to_string()),
        Ok(())
    );
    assert!(config(&root, ProfileMode::Fixed, true).validate().is_err());
    assert!(
        config(&root, ProfileMode::DatabaseZero, true)
            .validate()
            .is_ok()
    );
    let _ = fs::remove_dir_all(root);
}
