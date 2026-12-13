//! Host binary for the Embassy embedded-task template: runs the
//! producer/consumer pair on the executor's std platform and prints
//! the consumer's report. On an embedded target this entry point is
//! replaced by the HAL's `#[embassy_executor::main]` shape; the
//! tasks and the core do not change.

#![forbid(unsafe_code)]

use std::sync::mpsc;
use std::time::Duration;

use embassy_embedded_task_surface::start;

/// How long the host waits for the consumer's report before
/// declaring the run failed.
const REPORT_DEADLINE: Duration = Duration::from_secs(10);

fn main() {
    let (sender, receiver) = mpsc::channel();
    start(sender);
    match receiver.recv_timeout(REPORT_DEADLINE) {
        Ok(report) => {
            println!("consumer report: {} item(s): {:?}", report.count, report.labels);
        }
        Err(error) => {
            eprintln!("no consumer report within {REPORT_DEADLINE:?}: {error}");
            std::process::exit(1);
        }
    }
}
