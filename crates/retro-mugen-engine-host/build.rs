//! Tells the crate whether it is built for a 32-bit ARM target that assumes NEON, so that it can
//! use its NEON assembly (`src/images/premultiply.rs`).
//!
//! On stable Rust `cfg(target_feature = "neon")` is never true on 32-bit ARM. What does say that
//! the code may use NEON there is the target itself: the `thumbv7neon-*` triples.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(arm_neon)");
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.starts_with("thumbv7neon-") {
        println!("cargo::rustc-cfg=arm_neon");
    }
    println!("cargo::rerun-if-changed=build.rs");
}
