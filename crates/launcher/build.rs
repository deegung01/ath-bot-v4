fn main() {
    println!("cargo:rerun-if-changed=ath-bot_windows_amd64.syso");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let syso_path = format!("{}/ath-bot_windows_amd64.syso", dir.replace('\\', "/"));
        println!("cargo:rustc-link-arg={}", syso_path);
    }
}
