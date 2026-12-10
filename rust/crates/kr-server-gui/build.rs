use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../../../assets/brand/server-icon-256.png");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "linux" || target_arch != "x86_64" || target_env != "gnu" {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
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
}
