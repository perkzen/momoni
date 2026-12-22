//! One category picker for the transaction list and spending drill-downs.
use super::{CATEGORIES, Dashboard, Theme, Transaction, euro, row};
use gpui::{prelude::*, *};

const COLUMNS: usize = 3;

pub(super) struct Editor {
    pub(super) payment: Transaction,
    focus: Option<FocusHandle>,
    cursor: Option<usize>,
    error: Option<&'static str>,
}

fn options(debit: bool) -> Vec<&'static str> {
    CATEGORIES
        .iter()
        .copied()
        .filter(|name| match *name {
            "Income" | "Refund" => !debit,
            "People" | "Transfer" => true,
            _ => debit,
        })
        .collect()
}

impl Dashboard {
    pub(super) fn open_category(&mut self, payment: Transaction) {
        self.filters.edit = Some(Editor {
            payment,
            focus: None,
            cursor: None,
            error: None,
        });
    }

    fn set_category(&mut self, category: Option<&str>, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.filters.edit else {
            return;
        };
        let e = &editor.payment;
        match self
            .finance
            .categorize(e.id.0, e.id.1, &e.title, e.cents < 0, category)
        {
            Ok(()) => self.filters.edit = None,
            Err(error) => editor.error = Some(error),
        }
        cx.notify();
    }

    pub(in crate::ui) fn category_editor(
        &mut self,
        t: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let editor = self.filters.edit.as_mut()?;
        let focus = editor.focus.get_or_insert_with(|| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            focus
        });
        let e = &editor.payment;
        let debit = e.cents < 0;
        let choices = options(debit);
        let cursor = editor.cursor;
        let count = choices.len();
        let selected = choices
            .iter()
            .position(|&name| name == e.category)
            .unwrap_or(0);
        let icon = match e.route {
            Some((from, to)) => self.icons.marks.route(from, to, t, t.rail),
            None => self.icons.marks.tile(&e.name, &e.category, t),
        };
        let close = |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            this.filters.edit = None;
            cx.notify();
        };
        let header = row()
            .gap_3()
            .child(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(17.))
                            .child(e.label.clone()),
                    )
                    .child(
                        t.caption(format!("{}  ·  {}", e.account, e.date.format("%-d %b %Y")))
                            .text_size(px(13.))
                            .mt_1(),
                    ),
            )
            .child(div().font_weight(FontWeight::SEMIBOLD).child(euro(e.cents)))
            .child(
                row()
                    .id("close-category")
                    .aria_label("Close")
                    .size(px(28.))
                    .justify_center()
                    .rounded_full()
                    .bg(rgb(t.ink).alpha(0.055))
                    .text_color(rgb(t.muted))
                    .text_size(px(18.))
                    .child("×")
                    .cursor_pointer()
                    .hover(|r| r.bg(rgb(t.active)))
                    .on_click(cx.listener(close)),
            );
        let mut panel = div()
            .occlude()
            .track_focus(focus)
            .w(px(582.))
            .p_5()
            .bg(rgb(t.rail))
            .border_1()
            .border_color(rgb(t.rule))
            .rounded(px(20.))
            .shadow_lg()
            .child(header)
            .when(!e.title.eq_ignore_ascii_case(&e.label), |panel| {
                panel.child(
                    t.caption(e.title.clone())
                        .truncate()
                        .text_size(px(12.))
                        .mt_2(),
                )
            })
            .child(
                row()
                    .mt_5()
                    .mb_2()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(14.))
                            .child("Category"),
                    )
                    .child(
                        t.caption("Reset to automatic")
                            .id("reset-category")
                            .text_size(px(13.))
                            .cursor_pointer()
                            .hover(|r| r.text_color(rgb(t.ink)))
                            .on_click(cx.listener(|this, _, _, cx| this.set_category(None, cx))),
                    ),
            );
        for (i, group) in choices.chunks(COLUMNS).enumerate() {
            panel = panel.child(row().gap(px(6.)).mb(px(5.)).children(
                group.iter().enumerate().map(|(j, &name)| {
                    let index = i * COLUMNS + j;
                    let active = name == e.category;
                    row()
                        .id(("category", index))
                        .role(Role::Button)
                        .aria_label(name)
                        .aria_selected(active)
                        .w(px(176.))
                        .h(px(38.))
                        .gap_2()
                        .px(px(9.))
                        .rounded(px(9.))
                        .border_1()
                        .border_color(if cursor == Some(index) {
                            rgb(t.muted)
                        } else {
                            rgba(0)
                        })
                        .when(active, |r| r.bg(rgb(t.ink).alpha(0.1)))
                        .cursor_pointer()
                        .hover(|r| r.bg(rgb(t.active)))
                        .active(|r| r.opacity(0.7))
                        .child(self.icons.marks.symbol(name, 17.))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(name),
                        )
                        .when(active, |r| r.child(self.icons.marks.symbol("Check", 15.)))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.set_category(Some(name), cx)),
                        )
                }),
            ));
        }
        let note = if debit {
            "Applies to matching payments on this account. Transfers are excluded from spending."
        } else {
            "Applies to matching incoming payments on this account."
        };
        let panel = panel
            .child(
                t.caption(editor.error.unwrap_or(note))
                    .text_size(px(12.))
                    .mt_2(),
            )
            .on_action(cx.listener(move |this, _: &crate::FocusNext, _, cx| {
                if let Some(editor) = &mut this.filters.edit {
                    editor.cursor = Some((cursor.unwrap_or(selected) + 1) % count);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(move |this, _: &crate::FocusPrevious, _, cx| {
                if let Some(editor) = &mut this.filters.edit {
                    editor.cursor = Some((cursor.unwrap_or(selected) + count - 1) % count);
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let index = cursor.unwrap_or(selected);
                let last = choices.len() - 1;
                let next = match event.keystroke.key.as_str() {
                    "up" => index.saturating_sub(COLUMNS),
                    "down" => (index + COLUMNS).min(last),
                    "left" => index.saturating_sub(1),
                    "right" => (index + 1).min(last),
                    "enter" | "space" if cursor.is_some() => {
                        this.set_category(Some(choices[index]), cx);
                        return;
                    }
                    _ => return,
                };
                if let Some(edit) = &mut this.filters.edit {
                    edit.cursor = Some(next);
                }
                cx.notify();
            }));
        Some(
            div()
                .absolute()
                .inset_0()
                .size_full()
                .flex()
                .justify_center()
                .items_center()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .id("category-backdrop")
                        .occlude()
                        .bg(rgba(0x00000075))
                        .on_click(cx.listener(close)),
                )
                .child(panel),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::options;
    #[test]
    fn picker_keeps_direction_specific_rules() {
        let expenses = options(true);
        assert!(expenses.contains(&"Groceries"));
        assert!(!expenses.contains(&"Income"));
        assert!(!expenses.contains(&"Refund"));
        assert_eq!(options(false), ["People", "Transfer", "Income", "Refund"]);
    }
}
