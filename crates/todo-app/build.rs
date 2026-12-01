//! Embeds the application manifest and the icon into the executable, using the
//! resource compiler of the Windows SDK (`rc.exe`).

#[path = "src/icon_shape.rs"]
mod icon_shape;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=src/app.manifest");
    println!("cargo:rerun-if-changed=src/icon_shape.rs");

    let out = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).to_path_buf();
    let icon = out.join("app.ico");
    fs::write(
        &icon,
        icon_shape::icon_file(&[16, 24, 32, 48, 64, 128, 256]),
    )
    .expect("cannot write the icon");

    // Resource 1 of type 24 (RT_MANIFEST) is the application manifest; the
    // icon at id 1 is the one Explorer and the taskbar show.
    let manifest = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
        .join("src/app.manifest");
    // The resource compiler treats backslashes as escapes, so paths use forward slashes.
    let forward = |path: &Path| path.display().to_string().replace('\\', "/");
    let script = out.join("app.rc");
    let script_text = format!(
        "1 24 \"{}\"\n1 ICON \"{}\"\n",
        forward(&manifest),
        forward(&icon)
    );
    fs::write(&script, script_text).expect("cannot write the resource script");

    let compiled = out.join("app.res");
    let compiler =
        resource_compiler().unwrap_or_else(|| panic!("rc.exe from the Windows SDK was not found"));
    let status = Command::new(compiler)
        .arg("/nologo")
        .arg("/fo")
        .arg(&compiled)
        .arg(&script)
        .status()
        .expect("cannot start rc.exe");
    assert!(status.success(), "rc.exe failed");
    println!("cargo:rustc-link-arg-bins={}", compiled.display());
}

/// `rc.exe` of the newest Windows SDK, for this target's architecture.
fn resource_compiler() -> Option<PathBuf> {
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(|variable| {
            env::var_os(variable).map(|value| {
                PathBuf::from(value)
                    .join("Windows Kits")
                    .join("10")
                    .join("bin")
            })
        })
        .filter_map(|bin| fs::read_dir(bin).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|version| version.join(arch).join("rc.exe").exists())
        .max()
        .map(|version| version.join(arch).join("rc.exe"))
}
