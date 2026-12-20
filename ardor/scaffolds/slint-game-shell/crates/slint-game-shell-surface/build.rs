//! Build script: compile the `.slint` window into generated Rust code
//! for `slint::include_modules!`. A markup error is a build failure.

fn main() {
    slint_build::compile("ui/app-window.slint")
        .expect("slint-build: app-window.slint must compile");
}
