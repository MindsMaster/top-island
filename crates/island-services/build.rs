use std::path::{Path, PathBuf};

/// 无 cargo 依赖边 故从 target 找产物
fn main() {
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let target = manifest.join("../../target");

    for (file, env) in [
        ("island_cloudmusic_bridge.dll", "NCM_BRIDGE_DLL"),
        ("island_kugou_bridge.dll", "KUGOU_BRIDGE_DLL"),
        ("top-island-agent.exe", "AGENT_EXE"),
    ] {
        embed(&target, &out_dir, file, env);
    }
}

/// 没有产物则嵌空文件 不部署
fn embed(target: &Path, out_dir: &Path, file: &str, env: &str) {
    let dest = out_dir.join(file);
    let candidates = ["release", "debug"].map(|profile| target.join(profile).join(file));
    // 尚未编出的路径也须声明
    for candidate in &candidates {
        println!("cargo:rerun-if-changed={}", candidate.display());
    }
    match candidates.iter().find(|c| c.exists()) {
        Some(candidate) => {
            std::fs::copy(candidate, &dest).expect("copy artifact into OUT_DIR");
        }
        None => {
            std::fs::write(&dest, b"").expect("write empty placeholder");
            println!(
                "cargo:warning={file} not found under target/{{release,debug}}; \
                 its auto-deploy will be inert in this build. Run: cargo xtask bridge"
            );
        }
    }
    println!("cargo:rustc-env={env}={}", dest.display());
}
