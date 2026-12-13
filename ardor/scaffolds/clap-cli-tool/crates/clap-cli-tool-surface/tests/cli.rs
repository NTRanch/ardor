//! Headless surface tests: the CLI is driven through clap's
//! documented in-process test route — the command definition is
//! validated with `CommandFactory::command().debug_assert()`, and
//! argument vectors are parsed with `Parser::try_parse_from`,
//! asserting parsed values on valid input and `ErrorKind` on
//! invalid input. No subprocess, no terminal, no environment.

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser};
use clap_cli_tool_core::StoreError;
use clap_cli_tool_surface::{Cli, Command, run};

#[test]
fn command_definition_passes_clap_debug_asserts() {
    // The documented definition check: panics on an invalid
    // command definition (duplicate ids, bad relationships).
    Cli::command().debug_assert();
}

#[test]
fn parses_the_list_subcommand() {
    let cli = Cli::try_parse_from(["clap-cli-tool", "list"]).expect("valid vector");
    assert_eq!(cli.command, Command::List);
    let out = run(&cli).expect("list succeeds");
    assert_eq!(out, "#1 alpha\n#2 beta\n");
}

#[test]
fn parses_the_add_subcommand_and_runs_it() {
    let cli = Cli::try_parse_from(["clap-cli-tool", "add", "--id", "7", "--name", "anvil"])
        .expect("valid vector");
    assert_eq!(
        cli.command,
        Command::Add {
            id: 7,
            name: "anvil".to_owned()
        }
    );
    let out = run(&cli).expect("add succeeds");
    assert_eq!(out, "added #7 anvil\n");
}

#[test]
fn add_with_a_duplicate_id_surfaces_the_core_error() {
    let cli = Cli::try_parse_from(["clap-cli-tool", "add", "--id", "1", "--name", "dupe"])
        .expect("valid vector");
    assert_eq!(run(&cli), Err(StoreError::DuplicateId { id: 1 }));
}

#[test]
fn unknown_subcommand_is_an_error_kind() {
    let err = Cli::try_parse_from(["clap-cli-tool", "bogus"]).expect_err("invalid vector");
    // Measured on clap 4.6.10: an unrecognized subcommand in
    // subcommand position reports InvalidSubcommand.
    assert_eq!(err.kind(), ErrorKind::InvalidSubcommand);
}

#[test]
fn unknown_flag_is_an_error_kind() {
    let err = Cli::try_parse_from(["clap-cli-tool", "list", "--bogus"])
        .expect_err("invalid vector");
    assert_eq!(err.kind(), ErrorKind::UnknownArgument);
}

#[test]
fn missing_required_name_is_an_error_kind() {
    let err =
        Cli::try_parse_from(["clap-cli-tool", "add", "--id", "3"]).expect_err("invalid vector");
    assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
}

#[test]
fn help_is_display_help_not_a_failure() {
    let err = Cli::try_parse_from(["clap-cli-tool", "--help"]).expect_err("help is an Err value");
    assert_eq!(err.kind(), ErrorKind::DisplayHelp);
}
