//! Headless tests for the surface component's message logic.
//!
//! The documented boundary: Relm4 documents no in-process test
//! harness, and GTK widget construction needs a display — so
//! these tests drive `ItemsApp::apply` (the exact method
//! `SimpleComponent::update` delegates to) on a constructed model
//! and assert on the model. No GTK init, no window, no display.

use relm4_desktop_app_core::ItemStore;
use relm4_desktop_app_surface::{AppMsg, ItemsApp, demo_store};

#[test]
fn add_item_appends_with_the_next_id() {
    let mut app = ItemsApp::from_store(demo_store());
    app.apply(AppMsg::AddItem("delta".to_owned()));
    assert_eq!(app.store().len_items(), 4);
    assert_eq!(app.store().get(4).expect("assigned id").name(), "delta");
    assert_eq!(app.last_error(), None);
    assert!(app.summary().contains("4 item(s)"));
    assert!(app.summary().contains("delta"));
}

#[test]
fn empty_name_is_recorded_as_error_and_store_unchanged() {
    let mut app = ItemsApp::from_store(demo_store());
    app.apply(AppMsg::AddItem(String::new()));
    assert_eq!(app.store().len_items(), 3, "rejected add changed nothing");
    let error = app.last_error().expect("error recorded in the model");
    assert!(error.contains("must not be empty"), "error was: {error}");
    assert!(app.summary().contains("last error"));
}

#[test]
fn over_long_name_is_recorded_as_error() {
    let mut app = ItemsApp::from_store(ItemStore::new());
    app.apply(AppMsg::AddItem("x".repeat(65)));
    assert!(app.store().is_empty());
    let error = app.last_error().expect("error recorded in the model");
    assert!(error.contains("maximum length"), "error was: {error}");
}

#[test]
fn a_successful_add_clears_a_recorded_error() {
    let mut app = ItemsApp::from_store(demo_store());
    app.apply(AppMsg::AddItem(String::new()));
    assert!(app.last_error().is_some());
    app.apply(AppMsg::AddItem("delta".to_owned()));
    assert_eq!(app.last_error(), None);
    assert_eq!(app.store().len_items(), 4);
}

#[test]
fn empty_store_summary_is_the_bounded_empty_line() {
    let app = ItemsApp::from_store(ItemStore::new());
    assert_eq!(app.summary(), "0 item(s)");
}
