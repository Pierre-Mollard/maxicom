use super::*;
use crossterm::event::KeyEvent;

fn row(conn: u64, name: Option<&str>) -> ClientRow {
    ClientRow {
        conn,
        name: name.map(str::to_string),
        caller: None,
        since: Timestamp::now(),
        jobs: Vec::new(),
        last: None,
        always: Vec::new(),
        busy: false,
        narration: None,
    }
}

fn key(code: KeyCode) -> DialogAction {
    DialogAction::HandleKey(KeyEvent::new(code, KeyModifiers::NONE))
}

/// MAX-286 (step 5): the keys move the selection, a click selects; `d`, Delete or the button
/// ask about the selected client; `n`, Esc or Cancel only close the question; `y`, Enter or
/// the button take its row off and disconnect it, by its connection; with no client `d`
/// asks nothing. A label is the name, else the connection's number.
/// How: three clients, the moves; `d` then `n`; Delete then Esc; the button then Enter; `d`
/// then `y`; then an empty popup.
#[test]
fn keys_ask_then_disconnect() {
    let mut browser =
        ClientBrowser::new(vec![row(1, Some("py")), row(4, None), row(7, Some("sh"))]);
    assert_eq!(browser.rows[1].label(), "client 4");
    assert_eq!(browser.rows[0].label(), "'py'");
    browser.handle_action(DialogAction::Down);
    browser.handle_action(DialogAction::End);
    assert_eq!(browser.selected, 2);
    browser.handle_action(DialogAction::Pick(PopupTarget::ClientRow(1)));
    assert_eq!(browser.selected, 1);

    browser.handle_action(key(KeyCode::Char('d')));
    assert_eq!(browser.confirm, Some(1));
    assert!(matches!(
        browser.handle_action(key(KeyCode::Char('n'))),
        OverlayResponse::Handled
    ));
    assert_eq!(browser.confirm, None);
    browser.handle_action(key(KeyCode::Delete));
    browser.handle_action(DialogAction::Close);
    assert_eq!(
        (browser.confirm, browser.rows.len()),
        (None, 3),
        "Esc closes the question only"
    );

    browser.handle_action(DialogAction::Pick(PopupTarget::ClientDisconnect));
    let gone = browser.handle_action(DialogAction::Confirm);
    assert!(matches!(gone, OverlayResponse::DisconnectClient(4)));
    assert_eq!(browser.rows.len(), 2);
    browser.handle_action(DialogAction::End);
    browser.handle_action(key(KeyCode::Char('d')));
    let gone = browser.handle_action(key(KeyCode::Char('y')));
    assert!(matches!(gone, OverlayResponse::DisconnectClient(7)));
    assert_eq!(browser.selected, 0);

    let mut empty = ClientBrowser::new(Vec::new());
    empty.handle_action(key(KeyCode::Char('d')));
    assert_eq!(empty.confirm, None);
    assert!(matches!(
        empty.handle_action(DialogAction::Close),
        OverlayResponse::Close
    ));
}
