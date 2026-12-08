use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../../../assets/brand/icon.ico");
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
        println!("cargo:rustc-link-arg-bin=kr-player={}", compat_o.display());
        println!("cargo:rustc-link-arg-bin=kr-player=-Wl,--wrap=acosf,--wrap=atan2f");
        return;
    }

    if target_os != "windows" {
        return;
    }
    let icon = PathBuf::from("../../../assets/brand/icon.ico")
        .canonicalize()
        .expect("LANBoom icon");
    let rc = out.join("lanboom.rc");
    let object = out.join("lanboom-icon.o");
    fs::write(
        &rc,
        format!(
            "1 ICON \"{}\"\n",
            icon.display().to_string().replace('\\', "/")
        ),
    )
    .expect("LANBoom resource script");
    assert!(
        Command::new("x86_64-w64-mingw32-windres")
            .args(["-O", "coff", "-i"])
            .arg(&rc)
            .arg("-o")
            .arg(&object)
            .status()
            .expect("run windres")
            .success(),
        "compile LANBoom icon"
    );
    println!("cargo:rustc-link-arg-bin=kr-player={}", object.display());
}
