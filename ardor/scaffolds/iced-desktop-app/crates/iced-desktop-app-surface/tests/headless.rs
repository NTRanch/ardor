//! Headless tests for the Iced surface, per the documented test
//! route (docs.iced.rs/iced_test, "Basic Usage"): drive the app's
//! `update` function directly with messages and assert on the
//! resulting state, and run the view through the `iced_test`
//! `Simulator` — clicking widgets, collecting the messages they
//! produce, and finding displayed values. No window is opened and
//! no runtime is started.

use iced_desktop_app_surface::{DesktopApp, Message};
use iced_test::simulator;

#[test]
fn add_via_update_driving_lands_in_the_store() {
    let mut app = DesktopApp::new();
    app.update(Message::DraftChanged("anvil".to_owned()));
    app.update(Message::AddRequested);
    assert_eq!(app.item_count(), 1);
    assert_eq!(app.item_names(), vec!["anvil".to_owned()]);
    assert_eq!(app.draft(), "", "a successful add consumes the draft");
    assert_eq!(app.last_error(), None);
}

#[test]
fn rejected_add_keeps_draft_and_records_the_error() {
    let mut app = DesktopApp::new();
    app.update(Message::AddRequested);
    assert_eq!(app.item_count(), 0, "an empty draft adds nothing");
    assert!(
        app.last_error()
            .is_some_and(|error| error.contains("must not be empty")),
        "the core rejection is recorded as app state: {:?}",
        app.last_error()
    );
}

#[test]
fn remove_via_update_driving_forgets_the_item() {
    let mut app = DesktopApp::new();
    app.update(Message::DraftChanged("anvil".to_owned()));
    app.update(Message::AddRequested);
    app.update(Message::DraftChanged("lantern".to_owned()));
    app.update(Message::AddRequested);
    assert_eq!(app.item_count(), 2);
    app.update(Message::RemoveRequested(1));
    assert_eq!(app.item_names(), vec!["lantern".to_owned()]);
    app.update(Message::RemoveRequested(99));
    assert!(
        app.last_error()
            .is_some_and(|error| error.contains("no item with id 99")),
        "removing a missing id is a recorded rejection: {:?}",
        app.last_error()
    );
    assert_eq!(app.item_count(), 1, "the rejected remove changed nothing");
}

#[test]
fn simulator_click_add_produces_the_message_and_the_item() {
    let mut app = DesktopApp::new();
    app.update(Message::DraftChanged("anvil".to_owned()));

    let mut ui = simulator(app.view());
    assert!(ui.find("Add item").is_ok(), "the Add button is rendered");
    let _ = ui.click("Add item");
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        messages.contains(&Message::AddRequested),
        "clicking Add produces AddRequested: {messages:?}"
    );
    for message in messages {
        app.update(message);
    }
    assert_eq!(app.item_names(), vec!["anvil".to_owned()]);

    let mut ui = simulator(app.view());
    assert!(
        ui.find("#1 anvil").is_ok(),
        "the rebuilt view displays the added item (the row's exact text)"
    );
    assert!(ui.find("1 item(s)").is_ok(), "the count line is rendered");
}

#[test]
fn simulator_click_remove_produces_the_message() {
    let mut app = DesktopApp::demo();
    assert_eq!(app.item_count(), 2);

    let mut ui = simulator(app.view());
    let _ = ui.click("Remove");
    let messages: Vec<Message> = ui.into_messages().collect();
    assert_eq!(messages.len(), 1, "one Remove click, one message");
    assert!(
        matches!(messages[0], Message::RemoveRequested(_)),
        "the click produces a removal: {messages:?}"
    );
    for message in messages {
        app.update(message);
    }
    assert_eq!(app.item_count(), 1, "the removal lands in the store");
}
