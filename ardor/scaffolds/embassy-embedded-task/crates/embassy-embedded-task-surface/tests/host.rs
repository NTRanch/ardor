//! The surface's single host test: run the real executor on its
//! std platform, let the producer/consumer tasks drive the core
//! store, and assert on the consumer's report.
//!
//! Exactly one test in this process may run the executor: a
//! `#[task]`'s default pool size is 1, so a second spawn of the
//! same task in one process fails. Keep it that way — extend this
//! test's assertions rather than adding a second executor test.

use std::sync::mpsc;
use std::time::Duration;

use embassy_embedded_task_surface::{Report, SEED_LABELS, start};

/// Upper bound on the whole producer → signal → consumer round
/// trip; the work itself is milliseconds, so this only fires when
/// the executor or the time driver is broken.
const DEADLINE: Duration = Duration::from_secs(10);

#[test]
fn producer_consumer_roundtrip_reports_the_seeded_store() {
    let (sender, receiver) = mpsc::channel();
    start(sender);
    let report = receiver
        .recv_timeout(DEADLINE)
        .expect("the consumer reports within the deadline");
    let expected = Report {
        count: SEED_LABELS.len(),
        labels: SEED_LABELS.iter().map(|label| (*label).to_owned()).collect(),
    };
    assert_eq!(report, expected);
}
