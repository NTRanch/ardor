//! PARITY battery (GPUI surface): the core behaviour set
//! exercised end-to-end through this surface's factored
//! operations, with the SAME scripted sequence and the SAME
//! assertions as the TUI surface's `tests/parity.rs`. If the two
//! files' assertion sequences diverge, the template's parity gate
//! fails — the surfaces are one application in two presentations,
//! not two applications.
//!
//! Behaviour set of record (from the core crate):
//! insert (via add_draft), get, list, remove (via remove_by_id),
//! len_items (count). The mechanical coverage check
//! (`scripts/check-parity.sh`) additionally verifies that every
//! operation named in `scripts/parity-ops.txt` is exercised here.
//! The factored operations are plain methods, so this battery
//! needs no GPUI context; the framework route itself (entities,
//! windows) is covered by `tests/headless.rs`.

use gpui_dual_app_core::StoreError;
use gpui_dual_app_surface_gpui::GpuiApp;

#[test]
fn parity_sequence_matches_the_tui_surface() {
    let mut app = GpuiApp::new();

    // Seed state: two items, ascending ids, count 2.
    assert_eq!(app.store().len_items(), 2);
    let seeded_items = app.store().list();
    let seeded: Vec<&str> = seeded_items.iter().map(|i| i.name()).collect();
    assert_eq!(seeded, vec!["alpha", "beta"]);
    assert_eq!(app.store().get(1).expect("seeded").name(), "alpha");

    // Add a valid item through the surface's factored operation.
    app.set_draft("gamma");
    assert_eq!(app.add_draft(), Ok(()));
    assert_eq!(app.store().len_items(), 3);
    assert_eq!(app.draft(), "");
    assert_eq!(app.last_error(), None);
    assert_eq!(app.store().get(3).expect("added").name(), "gamma");

    // A rejected add leaves the store unchanged and records the error.
    app.set_draft("");
    assert_eq!(
        app.add_draft(),
        Err(StoreError::InvalidName {
            reason: "name must not be empty"
        })
    );
    assert_eq!(app.store().len_items(), 3);
    assert!(app.last_error().is_some());
    assert!(app.status_text().starts_with("error:"));

    // Remove an existing item through the surface's factored operation.
    let removed = app.remove_by_id(2).expect("seeded item removes");
    assert_eq!(removed.name(), "beta");
    assert_eq!(app.store().len_items(), 2);
    let remaining_items = app.store().list();
    let remaining: Vec<&str> = remaining_items.iter().map(|i| i.name()).collect();
    assert_eq!(remaining, vec!["alpha", "gamma"]);
    assert_eq!(app.last_error(), None);

    // Removing a missing id fails typed and changes nothing.
    assert_eq!(app.remove_by_id(99), Err(StoreError::NotFound { id: 99 }));
    assert_eq!(app.store().len_items(), 2);

    // Add once more; the status text reports the count in the shared format.
    app.set_draft("delta");
    assert_eq!(app.add_draft(), Ok(()));
    assert_eq!(app.store().len_items(), 3);
    assert!(app.status_text().contains("3 item(s)"));
}
