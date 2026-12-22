//! Native modal fields keep the passwords out of the GPUI view tree.
use momoni_services::gmail::{LABEL, Login};
use objc2::{MainThreadMarker, rc::Retained, sel};
use objc2_app_kit::{
    NSAlert, NSApplication, NSMenu, NSMenuItem, NSSecureTextField, NSTextField, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

const PASSWORDS: &str = "https://myaccount.google.com/apppasswords";
const FIRST: isize = 1000;
const THIRD: isize = 1002;

fn frame(y: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(0., y), NSSize::new(300., height))
}

fn secure(mtm: MainThreadMarker, y: f64, hint: &str) -> Retained<NSSecureTextField> {
    let field = NSSecureTextField::initWithFrame(mtm.alloc(), frame(y, 26.));
    field.setPlaceholderString(Some(&NSString::from_str(hint)));
    field
}

/// macOS sends ⌘V to a text field through the Edit menu, and Momoni has none.
fn edit_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let edit = NSMenu::new(mtm);
    for (name, action, key) in [
        ("Cut", sel!(cut:), "x"),
        ("Copy", sel!(copy:), "c"),
        ("Paste", sel!(paste:), "v"),
        ("Select All", sel!(selectAll:), "a"),
    ] {
        // SAFETY: every text field answers these standard actions.
        unsafe {
            edit.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(name),
                Some(action),
                &NSString::from_str(key),
            )
        };
    }
    let item = NSMenuItem::new(mtm);
    item.setSubmenu(Some(&edit));
    let bar = NSMenu::new(mtm);
    bar.addItem(&item);
    bar
}

fn ask(
    mtm: MainThreadMarker,
    title: &str,
    detail: &str,
    (view, first): (&NSView, &NSView),
    buttons: &[&str],
) -> isize {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(detail));
    alert.setAccessoryView(Some(view));
    for button in buttons {
        alert.addButtonWithTitle(&NSString::from_str(button));
    }
    alert.window().setInitialFirstResponder(Some(first));
    let app = NSApplication::sharedApplication(mtm);
    let menu = app.mainMenu();
    app.setMainMenu(Some(&edit_menu(mtm)));
    let answer = alert.runModal();
    app.setMainMenu(menu.as_deref());
    answer
}

/// `open` shows the page where Google creates app passwords.
pub fn connect(open: impl Fn(&str)) -> Option<Result<Login, &'static str>> {
    let mtm = MainThreadMarker::new()?;
    let address = NSTextField::initWithFrame(mtm.alloc(), frame(34., 26.));
    address.setPlaceholderString(Some(&NSString::from_str("Gmail address")));
    let password = secure(mtm, 0., "App password");
    let fields = NSView::initWithFrame(mtm.alloc(), frame(0., 60.));
    fields.addSubview(&address);
    fields.addSubview(&password);
    // SAFETY: both fields live in the same view until the prompt closes.
    unsafe { address.setNextKeyView(Some(&password)) };
    let detail = format!(
        "In Gmail, give Trade Republic’s statement emails the label {LABEL}. Then create an app password and paste it here.\n\nThe password opens your whole mailbox, but Momoni only reads that label and never changes an email. It stays in Keychain."
    );
    loop {
        let buttons = ["Connect", "Cancel", "Create App Password"];
        match ask(mtm, "Connect Gmail", &detail, (&fields, &address), &buttons) {
            FIRST => break,
            THIRD => open(PASSWORDS),
            _ => return None,
        }
    }
    let login = Login::new(
        &address.stringValue().to_string(),
        &password.stringValue().to_string(),
    );
    password.setStringValue(&NSString::from_str(""));
    Some(login)
}

pub fn statement_password() -> Option<String> {
    let mtm = MainThreadMarker::new()?;
    let field = secure(mtm, 0., "Statement password");
    let answer = ask(
        mtm,
        "Unlock statements",
        "Enter the password that opens Trade Republic’s PDFs. It stays in Keychain.",
        (&field, &field),
        &["Unlock", "Cancel"],
    );
    let password = field.stringValue().to_string();
    field.setStringValue(&NSString::from_str(""));
    (answer == FIRST).then_some(password)
}
