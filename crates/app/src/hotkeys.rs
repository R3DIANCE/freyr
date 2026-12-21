//! Keyboard tests: every binding in `workspace::bind_keys` resolves to the
//! right action in the right place, and the text-editing keys do what they say
//! in a real (headless) window with simulated keystrokes.
//!
//! Run with `cargo test -p freyr hotkeys`.

use gpui::{Focusable, KeyContext, Keystroke, OperatingSystem, TestAppContext, VisualTestContext};

const HOST: OperatingSystem = if cfg!(target_os = "macos") {
    OperatingSystem::Mac
} else if cfg!(windows) {
    OperatingSystem::Windows
} else {
    OperatingSystem::Linux
};

use crate::{components::text_input::TextInput, workspace};

/// Ctrl on Windows/Linux, Cmd on macOS (as `sec!` in workspace.rs).
fn sec(key: &str) -> String {
    if cfg!(target_os = "macos") { format!("cmd-{key}") } else { format!("ctrl-{key}") }
}

/// The action `keys` triggers with focus inside `contexts` (outermost first),
/// or None when nothing is bound there.
fn resolve(cx: &mut TestAppContext, keys: &str, contexts: &[&str]) -> Option<String> {
    let input: Vec<Keystroke> = keys.split(' ').map(|k| Keystroke::parse_with_os(k, HOST).unwrap_or_else(|_| panic!("bad keystroke {k}"))).collect();
    let stack: Vec<KeyContext> = contexts.iter().map(|c| KeyContext::parse(c).unwrap_or_else(|_| panic!("bad context {c}"))).collect();
    cx.update(|cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        let (bindings, _pending) = keymap.bindings_for_input(&input, &stack);
        bindings.first().map(|b| b.action().name().to_string())
    })
}

fn bound(cx: &mut TestAppContext) {
    cx.update(workspace::bind_keys);
}

const LIST: &[&str] = &["Mail"];
const SEARCH: &[&str] = &["Mail", "TextInput"];
const READER: &[&str] = &["Mail", "ReaderBody"];
const COMPOSER: &[&str] = &["Mail", "Composer", "TextInput"];

#[gpui::test]
fn global_shortcuts(cx: &mut TestAppContext) {
    bound(cx);
    for (key, action) in [
        ("n", "mail::Compose"),
        ("f", "mail::FocusSearch"),
        ("r", "mail::Refresh"),
        ("q", "mail::Quit"),
        (",", "mail::OpenSettings"),
        ("shift-x", "mail::OpenExtensions"),
        ("b", "mail::ToggleSidebar"),
    ] {
        // Work from the list and while typing alike.
        for ctx in [LIST, SEARCH, COMPOSER] {
            assert_eq!(resolve(cx, &sec(key), ctx).as_deref(), Some(action), "{} in {ctx:?}", sec(key));
        }
    }
    assert_eq!(resolve(cx, "ctrl-tab", LIST).as_deref(), Some("mail::NextAccount"));
    assert_eq!(resolve(cx, "escape", LIST).as_deref(), Some("mail::Cancel"));
    assert_eq!(resolve(cx, "down", LIST).as_deref(), Some("mail::SelectNext"));
    assert_eq!(resolve(cx, "up", LIST).as_deref(), Some("mail::SelectPrev"));
}

#[gpui::test]
fn single_key_shortcuts_only_when_not_typing(cx: &mut TestAppContext) {
    bound(cx);
    for (key, action) in [
        ("j", "mail::SelectNext"),
        ("k", "mail::SelectPrev"),
        ("s", "mail::ToggleStar"),
        ("u", "mail::ToggleRead"),
        ("e", "mail::Archive"),
        ("#", "mail::Trash"),
        ("shift-3", "mail::Trash"),
        ("delete", "mail::Trash"),
        ("!", "mail::ReportSpam"),
        ("r", "mail::Reply"),
        ("a", "mail::ReplyAll"),
        ("f", "mail::Forward"),
        ("c", "mail::Compose"),
        ("/", "mail::FocusSearch"),
        ("t", "mail::ToggleTheme"),
        ("g", "mail::GotoInbox"),
        ("o", "mail::OpenInGmail"),
    ] {
        assert_eq!(resolve(cx, key, LIST).as_deref(), Some(action), "{key} in the list");
        assert_eq!(resolve(cx, key, READER).as_deref(), Some(action), "{key} in the reader");
        // Typing a letter must type it, not archive or reply.
        let typing = resolve(cx, key, SEARCH);
        assert!(!typing.as_deref().is_some_and(|a| a.starts_with("mail::")), "{key} while typing gave {typing:?}");
    }
    // In a field, Delete deletes text instead of trashing the message.
    assert_eq!(resolve(cx, "delete", SEARCH).as_deref(), Some("text_input::Delete"));
}

#[gpui::test]
fn composer_shortcuts(cx: &mut TestAppContext) {
    bound(cx);
    assert_eq!(resolve(cx, &sec("enter"), COMPOSER).as_deref(), Some("composer::SendMessage"));
    assert_eq!(resolve(cx, "escape", COMPOSER).as_deref(), Some("composer::CloseComposer"));
    assert_eq!(resolve(cx, "tab", COMPOSER).as_deref(), Some("composer::NextField"));
    assert_eq!(resolve(cx, "shift-tab", COMPOSER).as_deref(), Some("composer::PrevField"));
    assert_eq!(resolve(cx, "enter", COMPOSER).as_deref(), Some("text_input::Newline"));
    assert_eq!(resolve(cx, "shift-enter", COMPOSER).as_deref(), Some("text_input::Newline"));
}

#[gpui::test]
fn reader_shortcuts(cx: &mut TestAppContext) {
    bound(cx);
    assert_eq!(resolve(cx, &sec("c"), READER).as_deref(), Some("reader::CopySelection"));
    assert_eq!(resolve(cx, &sec("a"), READER).as_deref(), Some("reader::SelectAllText"));
}

#[gpui::test]
fn text_editing_bindings(cx: &mut TestAppContext) {
    bound(cx);
    let mut expect = vec![
        ("backspace", "Backspace"),
        ("shift-backspace", "Backspace"),
        ("delete", "Delete"),
        ("left", "Left"),
        ("right", "Right"),
        ("up", "Up"),
        ("down", "Down"),
        ("shift-left", "SelectLeft"),
        ("shift-right", "SelectRight"),
        ("shift-up", "SelectUp"),
        ("shift-down", "SelectDown"),
        ("home", "Home"),
        ("end", "End"),
        ("shift-home", "SelectHome"),
        ("shift-end", "SelectEnd"),
        ("enter", "Newline"),
        ("shift-enter", "Newline"),
        ("shift-insert", "Paste"),
    ];
    let owned: Vec<(String, &str)> = vec![
        (sec("a"), "SelectAll"),
        (sec("v"), "Paste"),
        (sec("c"), "Copy"),
        (sec("x"), "Cut"),
        (sec("z"), "Undo"),
        (sec("shift-z"), "Redo"),
    ];
    if cfg!(target_os = "macos") {
        expect.extend([
            ("alt-left", "WordLeft"),
            ("alt-right", "WordRight"),
            ("alt-shift-left", "SelectWordLeft"),
            ("alt-shift-right", "SelectWordRight"),
            ("cmd-left", "Home"),
            ("cmd-right", "End"),
            ("cmd-shift-left", "SelectHome"),
            ("cmd-shift-right", "SelectEnd"),
            ("alt-backspace", "DeleteWordLeft"),
            ("alt-delete", "DeleteWordRight"),
            ("cmd-backspace", "DeleteToLineStart"),
        ]);
    } else {
        expect.extend([
            ("ctrl-left", "WordLeft"),
            ("ctrl-right", "WordRight"),
            ("ctrl-shift-left", "SelectWordLeft"),
            ("ctrl-shift-right", "SelectWordRight"),
            ("ctrl-backspace", "DeleteWordLeft"),
            ("ctrl-delete", "DeleteWordRight"),
            ("ctrl-y", "Redo"),
            ("ctrl-insert", "Copy"),
            ("shift-delete", "Cut"),
        ]);
    }
    let all = expect.iter().map(|(k, a)| (k.to_string(), *a)).chain(owned);
    for (key, action) in all {
        let want = format!("text_input::{action}");
        for ctx in [SEARCH, COMPOSER] {
            assert_eq!(resolve(cx, &key, ctx).as_deref(), Some(want.as_str()), "{key} in {ctx:?}");
        }
    }
}

// ------------------------------------------------- behaviour in a real window

/// A focused multi-line field holding `text`, caret at the end.
fn field<'a>(cx: &'a mut TestAppContext, text: &str, multiline: bool) -> (gpui::Entity<TextInput>, &'a mut VisualTestContext) {
    bound(cx);
    let (input, vcx) = cx.add_window_view(|_, cx| TextInput::new("", multiline, cx));
    let text = text.to_string();
    input.update(vcx, |i, cx| i.set_text(text, cx));
    vcx.update(|window, cx| {
        let handle = input.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    });
    vcx.run_until_parked();
    (input, vcx)
}

fn text(input: &gpui::Entity<TextInput>, cx: &mut VisualTestContext) -> String {
    input.read_with(cx, |i, _| i.text().to_string())
}

#[gpui::test]
fn ctrl_backspace_deletes_a_word(cx: &mut TestAppContext) {
    let (input, cx) = field(cx, "Thanks for the update", true);
    let word_left = if cfg!(target_os = "macos") { "alt-backspace" } else { "ctrl-backspace" };
    cx.simulate_keystrokes(word_left);
    assert_eq!(text(&input, cx), "Thanks for the ");
    cx.simulate_keystrokes(word_left);
    assert_eq!(text(&input, cx), "Thanks for ");
    cx.simulate_keystrokes("home");
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "alt-delete" } else { "ctrl-delete" });
    assert_eq!(text(&input, cx), " for ");
}

#[gpui::test]
fn shift_enter_breaks_the_line(cx: &mut TestAppContext) {
    let (input, cx) = field(cx, "Hi", true);
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("there");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(&input, cx), "Hi\nthere\n");
}

#[gpui::test]
fn basic_editing_keys(cx: &mut TestAppContext) {
    let (input, cx) = field(cx, "abc", false);
    cx.simulate_keystrokes("backspace");
    assert_eq!(text(&input, cx), "ab");
    cx.simulate_keystrokes("home delete");
    assert_eq!(text(&input, cx), "b");
    cx.simulate_input("x");
    assert_eq!(text(&input, cx), "xb");
    cx.simulate_keystrokes("end shift-left backspace");
    assert_eq!(text(&input, cx), "x");
    cx.simulate_keystrokes("shift-backspace");
    assert_eq!(text(&input, cx), "");
}

#[gpui::test]
fn clipboard_keys(cx: &mut TestAppContext) {
    let (input, cx) = field(cx, "copy me", false);
    cx.simulate_keystrokes(&format!("{} {}", sec("a"), sec("c")));
    assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some("copy me"));
    cx.simulate_keystrokes(&sec("x"));
    assert_eq!(text(&input, cx), "");
    cx.simulate_keystrokes(&format!("{} {}", sec("v"), sec("v")));
    assert_eq!(text(&input, cx), "copy mecopy me");
}

#[gpui::test]
fn word_navigation_and_selection(cx: &mut TestAppContext) {
    let (input, cx) = field(cx, "one two three", false);
    let (left, sel_left) =
        if cfg!(target_os = "macos") { ("alt-left", "alt-shift-left") } else { ("ctrl-left", "ctrl-shift-left") };
    cx.simulate_keystrokes(left);
    cx.simulate_keystrokes(sel_left);
    cx.simulate_keystrokes("backspace");
    assert_eq!(text(&input, cx), "one three");
}

#[gpui::test]
fn single_line_enter_submits_instead_of_breaking(cx: &mut TestAppContext) {
    let (input, cx) = field(cx, "search", false);
    cx.simulate_keystrokes("shift-enter enter");
    assert_eq!(text(&input, cx), "search");
}

#[gpui::test]
fn undo_and_redo(cx: &mut TestAppContext) {
    let (input, cx) = field(cx, "", true);
    cx.simulate_input("Hello");
    cx.simulate_input(" ");
    cx.simulate_input("world");
    assert_eq!(text(&input, cx), "Hello world");
    // Typed characters undo a word at a time.
    cx.simulate_keystrokes(&sec("z"));
    assert_eq!(text(&input, cx), "Hello ");
    cx.simulate_keystrokes(&sec("z"));
    assert_eq!(text(&input, cx), "Hello");
    cx.simulate_keystrokes(&sec("shift-z"));
    assert_eq!(text(&input, cx), "Hello ");
    if !cfg!(target_os = "macos") {
        cx.simulate_keystrokes("ctrl-y");
        assert_eq!(text(&input, cx), "Hello world");
    } else {
        cx.simulate_keystrokes("cmd-shift-z");
    }
    // Deletes are their own steps, and a new edit drops the redo history.
    let word_left = if cfg!(target_os = "macos") { "alt-backspace" } else { "ctrl-backspace" };
    cx.simulate_keystrokes(word_left);
    assert_eq!(text(&input, cx), "Hello ");
    cx.simulate_keystrokes(&sec("z"));
    assert_eq!(text(&input, cx), "Hello world");
    cx.simulate_keystrokes(&format!("{} {}", sec("a"), sec("x")));
    assert_eq!(text(&input, cx), "");
    cx.simulate_keystrokes(&sec("z"));
    assert_eq!(text(&input, cx), "Hello world");
    // Undo restores the selection too, so typing now would replace it.
    cx.simulate_keystrokes("end");
    cx.simulate_input("!");
    cx.simulate_keystrokes(&sec("shift-z"));
    assert_eq!(text(&input, cx), "Hello world!", "nothing to redo after a new edit");
    // Nothing left to undo past the start leaves the text alone.
    for _ in 0..10 {
        cx.simulate_keystrokes(&sec("z"));
    }
    assert_eq!(text(&input, cx), "");
}

#[gpui::test]
fn text_set_by_the_app_is_not_undone(cx: &mut TestAppContext) {
    let (input, cx) = field(cx, "> quoted reply", true);
    cx.simulate_keystrokes(&sec("z"));
    assert_eq!(text(&input, cx), "> quoted reply");
}
