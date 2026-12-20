//! Binary entry point: parse with clap, delegate to the core.
//!
//! The documented derive bootstrap (docs.rs/clap 4.6.10, crate
//! root example): `Cli::parse()` reads `std::env::args_os`, and
//! clap owns parse errors, `--help`, and `--version` (printing and
//! exiting itself). A domain rejection from the core is the
//! fallible boundary here: it is printed to stderr and mapped to
//! a non-zero exit code.
#![forbid(unsafe_code)]

use clap::Parser;
use clap_cli_tool_surface::{Cli, run};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
