//! The documented single-crate bindgen binary: its whole job is to
//! forward to `uniffi::uniffi_bindgen_main()` (feature `cli`, enabled
//! in this crate's `uniffi` dependency). Generation command of
//! record: see the scaffold README.

fn main() {
    uniffi::uniffi_bindgen_main()
}
