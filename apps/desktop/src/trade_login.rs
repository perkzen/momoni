//! Native modal fields keep the PIN out of the GPUI view tree.
use momoni_services::TradeLogin;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSApplication, NSSecureTextField, NSTextField, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

const FIRST: isize = 1000;

fn frame(y: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(0., y), NSSize::new(300., height))
}

/// `phone` is the number of the last sign-in. The risk is explained only the
/// first time.
pub fn prompt(phone: &str, again: bool) -> Option<Result<TradeLogin, &'static str>> {
    let mtm = MainThreadMarker::new()?;
    let number = NSTextField::initWithFrame(mtm.alloc(), frame(34., 26.));
    number.setPlaceholderString(Some(&NSString::from_str("Phone number, +386…")));
    number.setStringValue(&NSString::from_str(phone));
    let pin = NSSecureTextField::initWithFrame(mtm.alloc(), frame(0., 26.));
    pin.setPlaceholderString(Some(&NSString::from_str("PIN or password")));
    let fields = NSView::initWithFrame(mtm.alloc(), frame(0., 60.));
    fields.addSubview(&number);
    fields.addSubview(&pin);
    // SAFETY: both fields live in the same view until the prompt closes.
    unsafe { number.setNextKeyView(Some(&pin)) };

    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str("Sign in to Trade Republic"));
    alert.setInformativeText(&NSString::from_str(if again {
        "Approve it in the Trade Republic app afterwards. Your PIN or password is not saved."
    } else {
        "This is unofficial. Trade Republic’s agreement prohibits it, and they may close your account.\n\nMomoni only reads your balance and payments, but the session could also trade. It lasts about a day, then you sign in again. Your PIN or password is not saved."
    }));
    alert.setAccessoryView(Some(&fields));
    alert.addButtonWithTitle(&NSString::from_str("Sign In"));
    alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    let first: &NSView = if phone.is_empty() { &number } else { &pin };
    alert.window().setInitialFirstResponder(Some(first));
    let app = NSApplication::sharedApplication(mtm);
    let menu = app.mainMenu();
    app.setMainMenu(Some(&crate::form::edit_menu(mtm)));
    let answer = alert.runModal();
    app.setMainMenu(menu.as_deref());
    let secret = pin.stringValue().to_string();
    pin.setStringValue(&NSString::from_str(""));
    (answer == FIRST).then(|| TradeLogin::new(&number.stringValue().to_string(), secret))
}
