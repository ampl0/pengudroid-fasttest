//! End-to-end check of the virtual sensors through *real* exported C symbols:
//! compiles `fixtures/sensors-app/app.c` against `libpengudroid_shim.so` as a
//! DT_NEEDED dependency (the same link a native NDK/SDL game uses) and drives
//! the whole ASensorManager_* flow. `run-test.sh` also proves the readings
//! follow the shared device profile when it is changed between runs.
//!
//! A Rust-only test cannot catch a wrong C ABI (struct layout, NUL-terminated
//! strings, ASensorList semantics), so this fixture is the authoritative one.

use std::path::{Path, PathBuf};
use std::process::Command;

#[test]
fn sensors_app_enumerates_enables_and_delivers_live_events() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let script = manifest
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .join("fixtures/sensors-app/run-test.sh");
    assert!(script.is_file(), "missing {script:?}");

    // The fixture needs the shim built and a C compiler; otherwise these are
    // build-environment properties, not an app regression.
    let profile = std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().to_path_buf();
    if !profile.join("libpengudroid_shim.so").is_file() {
        eprintln!("skipping: libpengudroid_shim.so not built (cargo build -p pengudroid-shim)");
        return;
    }
    for cc in ["cc", "gcc"] {
        if Command::new(cc).arg("--version").output().is_ok() {
            break;
        }
        if cc == "gcc" {
            eprintln!("skipping: no C compiler (cc/gcc) for the sensors-app fixture");
            return;
        }
    }
    // Use the same workdir logic the fixture computes (drives gcc + links the
    // shim found on PATH-independent target dir).
    let out = Command::new("sh").arg(&script).output().expect("run sensors-app fixture");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stdout.contains("RESULT: OK"),
        "sensors-app fixture failed:\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}"
    );
    assert!(
        stdout.contains("event type=1 ts=") && stdout.contains("x=9.0000 y=10.0000 z=11.0000"),
        "profile-driven accelerometer reading missing:\n{stdout}"
    );
}
