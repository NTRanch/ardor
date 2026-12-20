# AGENTS.md

Estate template workspace (core/surface). Rust follows Tiger
Style Rust; the core crate stays framework-free (grep gate on
its manifest's [dependencies] section); the surface pins
fyrox = "=1.0.1" (CENSUS.md row 23). Build/test with
`cargo build --locked` + `cargo test --locked`.
