use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_obj = out_dir.join("app_res.o");

    let windres = ["x86_64-w64-mingw32-windres", "windres"]
        .into_iter()
        .find(|bin| {
            Command::new(bin)
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        })
        .expect("Could not find x86_64-w64-mingw32-windres or windres to embed Windows resources");

    let status = Command::new(windres)
        .args([
            "-I",
            "assets",
            "--target=pe-x86-64",
            "-O",
            "coff",
            "-i",
            "assets/app.rc",
            "-o",
        ])
        .arg(&res_obj)
        .status()
        .expect("Failed to execute windres");

    assert!(status.success(), "windres failed with status {status}");

    // Link the compiled COFF object directly so ld does not strip the .rsrc section.
    println!("cargo:rustc-link-arg={}", res_obj.display());
}
