use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));

    if target_os == "linux" && target_arch == "x86_64" && target_env == "gnu" {
        // Pin libm float trig symbols to GLIBC_2.2.5 so binaries built on bleeding-edge
        // glibc (>= 2.43) run natively on Debian 12/13, Ubuntu 22.04/24.04 LTS, etc.
        let compat_c = out.join("glibc-compat.c");
        let compat_o = out.join("glibc-compat.o");
        fs::write(
            &compat_c,
            concat!(
                "__asm__(\".symver old_acosf,acosf@GLIBC_2.2.5\");\n",
                "__asm__(\".symver old_atan2f,atan2f@GLIBC_2.2.5\");\n",
                "float old_acosf(float x);\n",
                "float old_atan2f(float y, float x);\n",
                "float __wrap_acosf(float x) { return old_acosf(x); }\n",
                "float __wrap_atan2f(float y, float x) { return old_atan2f(y, x); }\n",
            ),
        )
        .expect("write glibc-compat.c");
        let cc = env::var("CC").unwrap_or_else(|_| "cc".to_string());
        assert!(
            Command::new(cc)
                .args(["-O2", "-fPIC", "-c"])
                .arg(&compat_c)
                .arg("-o")
                .arg(&compat_o)
                .status()
                .expect("run cc for glibc-compat.o")
                .success(),
            "compile glibc-compat.o"
        );
        println!(
            "cargo:rustc-link-arg-bin=boom-server-gui={}",
            compat_o.display()
        );
        println!("cargo:rustc-link-arg-bin=boom-server-gui=-Wl,--wrap=acosf,--wrap=atan2f");
        return;
    }

    if target_os != "windows" {
        return;
    }
    let crate_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let resources = crate_dir.join("windows");
    let brand = crate_dir.join("../../../assets/brand");
    let script = resources.join("boom-server.rc");
    for path in [
        script.clone(),
        resources.join("boom-server.manifest"),
        brand.join("server-icon.ico"),
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    println!("cargo:rerun-if-env-changed=WINDRES");
    if target_env != "gnu" {
        println!("cargo:warning=BoomServer resources are only built for the windows-gnu target");
        return;
    }
    let windres = env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".into());
    let obj = out.join("boom-server-res.o");
    let status = Command::new(&windres)
        .arg("--input-format=rc")
        .arg("--output-format=coff")
        .arg("--codepage=65001")
        .arg("--include-dir")
        .arg(&brand)
        .arg("--include-dir")
        .arg(&resources)
        .arg("--input")
        .arg(&script)
        .arg("--output")
        .arg(&obj)
        .status()
        .unwrap_or_else(|error| panic!("cannot run {windres} for BoomServer resources: {error}"));
    assert!(
        status.success(),
        "{windres} failed for {}",
        script.display()
    );
    println!("cargo:rustc-link-arg-bin=boom-server-gui={}", obj.display());
}
