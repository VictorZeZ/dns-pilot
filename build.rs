use embed_manifest::{embed_manifest, manifest::ExecutionLevel, new_manifest};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let windows = std::env::var_os("CARGO_CFG_WINDOWS").is_some();
    let release = std::env::var("PROFILE").is_ok_and(|p| p == "release");
    if windows {
        // Release builds ask for admin rights; debug builds keep `cargo run` usable.
        let level = if release { ExecutionLevel::RequireAdministrator } else { ExecutionLevel::AsInvoker };
        embed_manifest(new_manifest("DnsPilot").requested_execution_level(level))
            .expect("failed to embed the Windows manifest");
    }
}
