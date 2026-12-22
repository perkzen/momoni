//! Small native forms. Text fields get paste, undo and VoiceOver from macOS.
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::{
    NSAlert, NSApplication, NSControl, NSMenu, NSMenuItem, NSPopUpButton, NSSecureTextField,
    NSTextField, NSView,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

const WIDTH: f64 = 320.;
const LABEL: f64 = 96.;
const ROW: f64 = 34.;

pub struct Field {
    label: &'static str,
    hint: &'static str,
    /// A menu instead of a text field when there are any.
    options: Vec<String>,
    value: String,
    /// Shows dots instead of what is typed.
    secret: bool,
}
impl Field {
    pub fn text(label: &'static str, hint: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            hint,
            options: vec![],
            value: value.into(),
            secret: false,
        }
    }
    pub fn secret(label: &'static str, hint: &'static str) -> Self {
        Self {
            secret: true,
            ..Self::text(label, hint, "")
        }
    }
    pub fn choice(
        label: &'static str,
        options: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        let options: Vec<String> = options.into_iter().map(Into::into).collect();
        Self {
            label,
            hint: "",
            value: options.first().cloned().unwrap_or_default(),
            options,
            secret: false,
        }
    }
}

pub struct Form {
    pub title: String,
    pub detail: String,
    pub action: &'static str,
    pub fields: Vec<Field>,
    /// Shown instead of the detail when the last answer was refused.
    pub error: Option<&'static str>,
}

enum Input {
    Text(Retained<NSTextField>),
    Menu(Retained<NSPopUpButton>),
}
impl Input {
    fn control(&self) -> &NSControl {
        match self {
            Self::Text(field) => field,
            Self::Menu(menu) => menu,
        }
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

/// ⌘V and friends only reach a text field through a menu, and Momoni has none.
pub(crate) fn edit_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let edit = NSMenu::new(mtm);
    for (name, action, key) in [
        ("Undo", sel!(undo:), "z"),
        ("Cut", sel!(cut:), "x"),
        ("Copy", sel!(copy:), "c"),
        ("Paste", sel!(paste:), "v"),
        ("Select All", sel!(selectAll:), "a"),
    ] {
        // SAFETY: these are the standard text actions, sent to the focused field.
        unsafe {
            edit.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(name),
                Some(action),
                &NSString::from_str(key),
            );
        }
    }
    let item = NSMenuItem::new(mtm);
    item.setSubmenu(Some(&edit));
    let menu = NSMenu::new(mtm);
    menu.addItem(&item);
    menu
}

impl Form {
    pub fn values(&self) -> Vec<&str> {
        self.fields.iter().map(|f| f.value.trim()).collect()
    }

    /// False when the owner cancels. What was typed stays for another try.
    /// Call it outside a GPUI update, because the dialog runs its own loop.
    pub fn ask(&mut self) -> bool {
        let Some(mtm) = MainThreadMarker::new() else {
            return false;
        };
        let height = ROW * self.fields.len() as f64;
        let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, height));
        let inputs: Vec<Input> = self
            .fields
            .iter()
            .enumerate()
            .map(|(i, field)| {
                let y = height - ROW * (i + 1) as f64 + 5.;
                let name = NSString::from_str(field.label);
                let label = NSTextField::labelWithString(&name, mtm);
                label.setFrame(rect(0., y + 2., LABEL, 18.));
                view.addSubview(&label);
                let frame = rect(LABEL, y, WIDTH - LABEL, 24.);
                let value = NSString::from_str(&field.value);
                let input = if field.options.is_empty() {
                    let text = if field.secret {
                        let text =
                            NSSecureTextField::initWithFrame(NSSecureTextField::alloc(mtm), frame);
                        Retained::into_super(text)
                    } else {
                        NSTextField::initWithFrame(NSTextField::alloc(mtm), frame)
                    };
                    text.setPlaceholderString(Some(&NSString::from_str(field.hint)));
                    text.setStringValue(&value);
                    Input::Text(text)
                } else {
                    let menu = NSPopUpButton::initWithFrame_pullsDown(
                        NSPopUpButton::alloc(mtm),
                        frame,
                        false,
                    );
                    for option in &field.options {
                        menu.addItemWithTitle(&NSString::from_str(option));
                    }
                    menu.selectItemWithTitle(&value);
                    Input::Menu(menu)
                };
                view.addSubview(input.control());
                input
            })
            .collect();
        for pair in inputs.windows(2) {
            // SAFETY: both views live in `view` until the dialog closes.
            unsafe { pair[0].control().setNextKeyView(Some(pair[1].control())) };
        }

        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&self.title));
        alert.setInformativeText(&NSString::from_str(self.error.unwrap_or(&self.detail)));
        alert.setAccessoryView(Some(&view));
        let first = inputs.iter().find(|i| matches!(i, Input::Text(_)));
        if let Some(first) = first {
            alert
                .window()
                .setInitialFirstResponder(Some(first.control()));
        }
        alert.addButtonWithTitle(&NSString::from_str(self.action));
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));

        let app = NSApplication::sharedApplication(mtm);
        let previous = app.mainMenu();
        app.setMainMenu(Some(&edit_menu(mtm)));
        let accepted = alert.runModal() == 1000;
        app.setMainMenu(previous.as_deref());

        for (field, input) in self.fields.iter_mut().zip(&inputs) {
            field.value = match input {
                Input::Text(text) => text.stringValue().to_string(),
                Input::Menu(menu) => menu
                    .titleOfSelectedItem()
                    .map(|title| title.to_string())
                    .unwrap_or_default(),
            };
        }
        accepted
    }
}
