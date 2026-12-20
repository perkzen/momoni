//! Native modal fields keep credentials out of the GPUI view tree and clipboard.
use momoni_services::TradeLogin;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSSecureTextField, NSTextField};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

pub fn prompt() -> Option<Result<TradeLogin, &'static str>> {
    let mtm = MainThreadMarker::new()?;
    let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(300., 26.));
    let ask = |title: &str, detail: &str, field: &NSTextField, action: &str| {
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(detail));
        alert.setAccessoryView(Some(field));
        alert.window().setInitialFirstResponder(Some(field));
        alert.addButtonWithTitle(&NSString::from_str(action));
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));
        alert.runModal() == 1000
    };
    let phone = NSTextField::initWithFrame(mtm.alloc(), frame);
    phone.setPlaceholderString(Some(&NSString::from_str("+386…")));
    if !ask(
        "Unofficial Trade Republic connection",
        "Section 2.3 prohibits unofficial access. Trade Republic may terminate your account. Momoni only reads data, but the session may allow trading. Enter your phone number with country code to proceed.",
        &phone,
        "Continue",
    ) {
        return None;
    }
    let pin = NSSecureTextField::initWithFrame(mtm.alloc(), frame);
    if !ask(
        "Trade Republic PIN",
        "Momoni sends your phone number and PIN directly to Trade Republic. Only the session is saved in Keychain. Recent EUR activity and balances are saved locally without encryption.",
        &pin,
        "Request approval",
    ) {
        return None;
    }
    let login = TradeLogin::new(
        phone.stringValue().to_string().replace(' ', ""),
        pin.stringValue().to_string(),
    );
    pin.setStringValue(&NSString::from_str(""));
    Some(login)
}
