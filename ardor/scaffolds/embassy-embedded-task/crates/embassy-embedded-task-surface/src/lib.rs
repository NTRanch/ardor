//! Embassy surface for the embedded-task template.
//!
//! The only crate that depends on Embassy. It owns the shared
//! statics, the `#[task]` producer/consumer pair that drives the
//! framework-free core store, and the executor bootstrap.
//!
//! Census of record: CENSUS.md row 24 — `embassy-executor` 0.10.0,
//! licence MIT OR Apache-2.0 (crates.io `"max_stable_version":
//! "0.10.0"`). Host route: features `platform-std` +
//! `executor-thread` (0.10.0 has no `arch-*` feature). Companion
//! pins: `embassy-sync` 0.9.0 and `embassy-time` 0.5.2 (std driver),
//! each from its own crates.io record. See the local-embassy docs
//! digest for the feature graph this set is chosen against.
//!
//! Shape: a producer task adds the seed labels to the shared store
//! (paced by `embassy-time`), then signals readiness; a consumer
//! task waits for the signal, reads the store, and delivers a
//! [`Report`] out of the executor through an `std::sync::mpsc`
//! sender passed as a task argument. `Executor::run` never returns,
//! so [`start`] runs the executor on its own std thread — the
//! documented host route; an embedded target instead calls `run`
//! from its entry point with its HAL's platform feature.

#![forbid(unsafe_code)]

use std::sync::mpsc::Sender;

use embassy_embedded_task_core::ItemStore;
use embassy_executor::{Executor, Spawner};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Timer};

/// The seed labels the producer task adds, in order.
pub const SEED_LABELS: [&str; 3] = ["alpha", "bravo", "charlie"];

/// The pace between the producer's adds (real elapsed time on the
/// std time driver).
pub const PRODUCER_PACE: Duration = Duration::from_millis(1);

/// The shared store, behind the embassy-sync async mutex. Domain
/// state lives only here (and in the core types) — never in a task's
/// stack frame beyond a single call.
static STORE: Mutex<CriticalSectionRawMutex, ItemStore> = Mutex::new(ItemStore::new());

/// Producer → consumer readiness: signalled once the seed adds are
/// complete (successfully or not — the consumer reports what it
/// finds either way).
static READY: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// What the consumer task observed in the store: the item count and
/// the labels in insertion order. The host test asserts on this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// How many items the store held when the consumer read it.
    pub count: usize,
    /// The items' labels, in insertion order.
    pub labels: Vec<String>,
}

/// Producer task: add each seed label to the shared store, paced by
/// the timer, then signal readiness.
///
/// A rejected add (a core validation error) ends production early:
/// the signal still fires, so the consumer reports the store as it
/// stands instead of waiting forever.
#[embassy_executor::task]
async fn producer_task() {
    for label in SEED_LABELS {
        Timer::after(PRODUCER_PACE).await;
        let added = STORE.lock().await.add(label);
        if added.is_err() {
            break;
        }
    }
    READY.signal(());
}

/// Consumer task: wait for the producer's signal, snapshot the
/// store, and deliver the report through `report_sender`.
///
/// The mutex guard is dropped before the send, and the send itself
/// is best-effort: if the host side has already timed out and
/// dropped the receiver, the loss is observable on that side as a
/// timeout — the task has nothing further it can do.
#[embassy_executor::task]
async fn consumer_task(report_sender: Sender<Report>) {
    READY.wait().await;
    let report = {
        let store = STORE.lock().await;
        Report {
            count: store.len(),
            labels: store.list().iter().map(|item| item.label().to_owned()).collect(),
        }
    };
    let _ = report_sender.send(report);
}

/// Spawn the producer/consumer pair into `spawner`.
///
/// # Errors
/// Returns the executor's `SpawnError` if a task pool is exhausted —
/// in this template that means the pair was already spawned in this
/// process (a `#[task]`'s default pool size is 1).
pub fn spawn_pair(spawner: Spawner, report_sender: Sender<Report>) -> Result<(), embassy_executor::SpawnError> {
    // In embassy-executor 0.10 the task call itself returns the
    // `Result<SpawnToken, SpawnError>`; `Spawner::spawn` takes the
    // token and returns `()`.
    spawner.spawn(producer_task()?);
    spawner.spawn(consumer_task(report_sender)?);
    Ok(())
}

/// Start the app on the documented host route: the real executor,
/// running on its own std thread, with the pair spawned from the
/// `run` init closure. Results arrive on the channel whose sender
/// is passed here (the consumer holds the matching sender).
///
/// The executor is leaked into a `Box` to give `run` the
/// `&'static mut` it requires; the thread parks inside `run`
/// forever, which is the executor's designed shape — the host
/// process reaps it at exit.
pub fn start(report_sender: Sender<Report>) {
    std::thread::spawn(move || {
        let executor: &'static mut Executor = Box::leak(Box::new(Executor::new()));
        executor.run(|spawner| {
            let spawned = spawn_pair(spawner, report_sender);
            assert!(spawned.is_ok(), "the pair spawns exactly once per process");
        });
    });
}
