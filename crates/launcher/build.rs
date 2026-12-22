use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=ath-bot_windows_amd64.syso");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let dst = out_dir.join("ath-bot_windows_amd64.syso");
        std::fs::copy(manifest_dir.join("ath-bot_windows_amd64.syso"), &dst)
            .expect("copy ath-bot_windows_amd64.syso to OUT_DIR");
        let syso_path = dst.display().to_string().replace('\\', "/");
        println!("cargo:rustc-link-arg={}", syso_path);
    }
}
