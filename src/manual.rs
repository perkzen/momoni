use crate::model::parse_eur;
use gpui::{FocusHandle, Keystroke};

pub const BROKERS: [&str; 2] = ["Trade Republic", "OTP INR"];

pub struct Entry {
    pub broker: usize,
    pub fields: [String; 2],
    pub active: usize,
    pub focus: FocusHandle,
    pub invalid: bool,
    pub selected: bool,
}

impl Entry {
    pub fn new(broker: usize, saved: Option<[i64; 2]>, focus: FocusHandle) -> Self {
        let fields = saved
            .map(|values| values.map(|n| format!("{}.{:02}", n / 100, n % 100)))
            .unwrap_or_default();
        Self {
            broker,
            fields,
            active: 0,
            focus,
            invalid: false,
            selected: true,
        }
    }
    pub fn activate(&mut self, field: usize) {
        self.active = field;
        self.selected = true;
        self.invalid = false;
    }
    pub fn type_key(&mut self, key: &Keystroke) {
        self.invalid = false;
        if key.modifiers.platform {
            if key.key == "a" {
                self.selected = true;
            }
            return;
        }
        let text = &mut self.fields[self.active];
        let stroke = key.key_char.as_deref().unwrap_or(&key.key);
        match key.key.as_str() {
            "tab" => {
                self.activate(1 - self.active);
                return;
            }
            "backspace" | "delete" => {
                if self.selected {
                    text.clear()
                } else {
                    text.pop();
                }
            }
            _ if stroke.len() == 1 && "0123456789.,".contains(stroke) => {
                if self.selected {
                    text.clear()
                }
                if matches!(stroke, "." | ",") {
                    if !text.contains('.') {
                        if text.is_empty() {
                            text.push('0')
                        }
                        text.push('.');
                    }
                } else if text
                    .split_once('.')
                    .map_or(text.len() < 12, |(_, p)| p.len() < 2)
                {
                    text.push_str(stroke)
                }
            }
            _ => return,
        }
        self.selected = false;
    }
}

pub fn amounts(fields: &[String; 2]) -> Option<[i64; 2]> {
    if fields.iter().all(String::is_empty) {
        return None;
    }
    let read = |s: &str| {
        if s.is_empty() {
            Some(0)
        } else {
            parse_eur(s).filter(|n| *n >= 0)
        }
    };
    let pair = [read(&fields[0])?, read(&fields[1])?];
    pair[0].checked_add(pair[1])?;
    Some(pair)
}

#[test]
fn manual_values() {
    let pair = |a: &str, b: &str| amounts(&[a.into(), b.into()]);
    assert_eq!(pair("123.45", "90"), Some([12345, 9000]));
    assert_eq!(pair("", "0"), Some([0, 0]));
    assert_eq!(pair("", ""), None);
    assert_eq!(pair("-1", "1"), None);
    assert_eq!(pair("1.", "0"), None);
}
