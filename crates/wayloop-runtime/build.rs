//! Enables the file lock of the writer of the ledger (`src/ledger/lock.rs`) on a compiler that
//! has `File::try_lock`, stable since Rust 1.89; the minimum supported version of the workspace
//! is 1.85 (#50, question of the lock, open for the maintainer). It reads the version of the
//! compiler Cargo gives in `RUSTC` and nothing else.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a build script reads the environment and runs the compiler"
)]

use std::env;
use std::process::Command;

/// The first minor version of Rust 1 with `File::lock` and `File::try_lock`.
const FILE_LOCK_MINOR: u32 = 89;

fn main() {
    println!("cargo::rustc-check-cfg=cfg(wayloop_file_lock)");
    println!("cargo::rerun-if-env-changed=RUSTC");
    let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let Ok(output) = Command::new(rustc).arg("--version").output() else {
        return;
    };
    let version = String::from_utf8_lossy(&output.stdout);
    // `rustc 1.97.0 (...)`: the minor version is the second number.
    let minor = version
        .split_whitespace()
        .nth(1)
        .and_then(|number| number.split('.').nth(1))
        .and_then(|minor| minor.parse::<u32>().ok());
    if minor.is_some_and(|minor| minor >= FILE_LOCK_MINOR) {
        println!("cargo::rustc-cfg=wayloop_file_lock");
    }
}
