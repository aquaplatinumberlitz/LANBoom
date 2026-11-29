use kr_service::{account_serving::Config, platform::provision_private_dir};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
};

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let path = fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("kr-b4-live-tls-{:016x}", getrandom::u64().unwrap()));
        provision_private_dir(&path).unwrap();
        let dir = Self(path);
        dir.write("accounts.sqlite", b"");
        dir
    }

    fn write(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&path).unwrap().write_all(contents).unwrap();
        path
    }

    fn account_config(&self) -> Value {
        json!({
            "database": self.0.join("accounts.sqlite"),
            "launch_socket": self.0.join("launch.sock"),
            "launch_ttl_seconds": 60,
        })
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn b4_live_probe_defaults_off() {
    let dir = TestDir::new();
    let config: Config = serde_json::from_value(dir.account_config()).unwrap();
    assert!(!config.enable_b4_live_probe);
    config.validate().unwrap();
}

#[test]
fn pc_room_benefit_is_rejected_even_with_the_probe_disabled() {
    let dir = TestDir::new();
    let disabled = include_str!("../../../../server/profiles/f6-events-disabled.json");
    let mut policy: Value = serde_json::from_str(disabled).unwrap();
    policy["systems"]["PCRoomBenefit"] = json!({"enabled": false});
    let path = dir.write("f6-policy.json", policy.to_string().as_bytes());
    for enabled in [false, true] {
        let mut input = dir.account_config();
        input["enable_b4_live_probe"] = json!(enabled);
        input["f6_events_policy"] = json!(path);
        let config: Config = serde_json::from_value(input).unwrap();
        let error = config.validate().unwrap_err();
        assert!(error.to_string().contains("PCRoomBenefit is excluded"));
    }
}

#[test]
fn b4_live_probe_requires_a_bounded_tls_config() {
    let dir = TestDir::new();
    let mut input = dir.account_config();
    input["enable_b4_live_probe"] = json!(true);
    let config: Config = serde_json::from_value(input.clone()).unwrap();
    assert_eq!(
        config.validate().unwrap_err().to_string(),
        "enable_b4_live_probe requires prelogin_tls",
    );

    // Config validation checks key privacy and length. Listener startup
    // separately loads the pinned certificate and parses the actual key.
    let key = dir.write("tls.key", b"test key");
    input["profile_mode"] = json!("database_zero");
    input["patched_949x_names"] = json!(true);
    input["prelogin_tls"] = json!({
        "bind": "127.0.0.1:50000",
        "certificate": {
            "path": dir.0.join("tls.der"),
            "bytes": 1,
            "sha256": "0".repeat(64),
        },
        "private_key": key,
        "max_connections": 4,
        "max_unauthenticated": 2,
        "max_per_ip": 2,
        "prelogin_seconds": 10,
        "session_ttl_seconds": 60,
        "session_idle_seconds": 30,
    });
    let config: Config = serde_json::from_value(input.clone()).unwrap();
    assert!(config.enable_b4_live_probe);
    config.validate().unwrap();

    input["prelogin_tls"]["max_connections"] = json!(129);
    let config: Config = serde_json::from_value(input).unwrap();
    assert_eq!(
        config.validate().unwrap_err().to_string(),
        "prelogin TLS bounds",
    );
}
