//! Linker plumbing for the embedded target: copy `memory.x` into
//! the linker search path (`OUT_DIR`), per the cortex-m-rt
//! contract. RTIC replaces `#[entry]`, not this contract. On host
//! builds the copy is harmless and unused.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let memory_x = PathBuf::from("memory.x");
    fs::copy(&memory_x, out_dir.join("memory.x")).expect("memory.x copies to OUT_DIR");
    println!("cargo:rustc-link-search={}", out_dir.display());
    println!("cargo:rerun-if-changed=memory.x");
}
