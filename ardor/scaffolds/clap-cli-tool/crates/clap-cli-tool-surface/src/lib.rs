//! clap surface for the cli-tool template.
//!
//! The only crate that depends on clap. Owns the [`Cli`] type —
//! a `clap::Parser` with a [`Command`] subcommand enum (`list` /
//! `add`) — and the dispatch that translates parsed values into
//! calls on the framework-free core store. All domain rules live
//! in `clap-cli-tool-core`; dispatch does translation only.
//!
//! Census of record: CENSUS.md row 19 — clap 4.6.10, licence
//! MIT OR Apache-2.0 (crates.io `"max_stable_version": "4.6.10"`).
#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use clap_cli_tool_core::{ItemStore, StoreError};

/// The command-line interface: an item-store tool.
///
/// The derive API of record (docs.rs/clap 4.6.10, crate root
/// example): a `Parser` struct whose `#[command(subcommand)]`
/// field carries the subcommand enum.
#[derive(Debug, Parser, PartialEq, Eq)]
#[command(name = "clap-cli-tool", version, about = "A bounded in-memory item store, driven from the command line", long_about = None)]
pub struct Cli {
    /// The operation to perform.
    #[command(subcommand)]
    pub command: Command,
}

/// The operations the tool performs, one variant per subcommand.
#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum Command {
    /// List every stored item, in ascending id order.
    List,
    /// Add one item under an explicit id.
    Add {
        /// The id to store the item under.
        #[arg(long)]
        id: u32,
        /// The item's name (validated by the core store).
        #[arg(long)]
        name: String,
    },
}

/// A store seeded with two items, so `list` on a fresh process
/// shows the list shape, not an empty result.
fn seeded_store() -> ItemStore {
    let mut store = ItemStore::new();
    let first = store.insert(1, "alpha");
    assert!(first.is_ok(), "seed insert is valid by construction");
    let second = store.insert(2, "beta");
    assert!(second.is_ok(), "seed insert is valid by construction");
    store
}

/// Run one parsed command against a fresh seeded store and return
/// the text the binary prints.
///
/// Domain rejections come back as the core's typed [`StoreError`];
/// the binary decides how to present them (stderr + non-zero
/// exit). Parse failures never reach here — they are clap's
/// `Error` channel, handled by `Parser::parse` in `main`.
pub fn run(cli: &Cli) -> Result<String, StoreError> {
    let mut store = seeded_store();
    match &cli.command {
        Command::List => {
            let mut out = String::new();
            for item in store.list() {
                out.push_str(&format!("#{} {}\n", item.id(), item.name()));
            }
            Ok(out)
        }
        Command::Add { id, name } => {
            let item = store.insert(*id, name)?;
            Ok(format!("added #{} {}\n", item.id(), item.name()))
        }
    }
}
