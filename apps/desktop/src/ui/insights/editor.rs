//! One category picker for the transaction list and spending drill-downs.
use super::super::merchants::Mark;
use super::{CATEGORIES, Dashboard, Glow, PILL, Theme, Transaction, euro, row, veil};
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
    pub(super) fn open_category(&mut self, payment: Transaction, animate: bool) {
        let editor = Editor {
            payment,
            focus: None,
            cursor: None,
            error: None,
        };
        self.filters.edit.open(editor, animate);
    }

    fn set_category(&mut self, category: Option<&str>, cx: &mut Context<Self>) {
        let animate = self.moves();
        let Some(editor) = self.filters.edit.get_mut() else {
            return;
        };
        let e = &editor.payment;
        match self
            .finance
            .categorize(e.id.0, e.id.1, &e.title, e.cents < 0, category)
        {
            Ok(()) => {
                self.filters.edit.close(animate);
            }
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
        if let Some(editor) = self.filters.edit.get_mut()
            && editor.focus.is_none()
        {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            editor.focus = Some(focus);
        }
        let open = self.filters.edit.is_open();
        let shown = self.filters.edit.progress();
        let editor = self.filters.edit.drawn()?;
        let e = &editor.payment;
        let debit = e.cents < 0;
        // A category belongs to a name, and this one is shared by every shop.
        let named = e.mark != Mark::Card;
        let choices = if named { options(debit) } else { vec![] };
        let cursor = editor.cursor;
        let count = choices.len();
        let selected = choices
            .iter()
            .position(|&name| name == e.category)
            .unwrap_or(0);
        let icon = self.icons.marks.payment(e, t, t.raised);
        let close = |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            this.filters.edit.close(this.moves());
            cx.notify();
        };
        let account = self.account_name(e.id.0, &e.account);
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
                        t.caption(format!("{account}  ·  {}", e.date.format("%-d %b %Y")))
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
                    .cursor_pointer()
                    .glow(rgb(t.ink).alpha(0.08), PILL)
                    .child(self.icons.marks.symbol("Close", 14.))
                    .on_click(cx.listener(close)),
            );
        let mut panel = div()
            .occlude()
            .when_some(editor.focus.as_ref(), |d, focus| d.track_focus(focus))
            .relative()
            .top(px(10. * (1. - shown)))
            .opacity(shown)
            .w(px(582.))
            .p_5()
            .bg(rgb(t.raised))
            .border_1()
            .border_color(rgb(t.rule))
            .rounded(px(20.))
            .shadow_lg()
            .child(header)
            .when(named && !e.title.eq_ignore_ascii_case(&e.label), |panel| {
                panel.child(
                    t.caption(e.title.clone())
                        .truncate()
                        .text_size(px(12.))
                        .mt_2(),
                )
            })
            .when(e.pending, |panel| {
                let note = if !debit || e.category == "Transfer" {
                    "Pending. It is not in your balance until your bank finishes the payment."
                } else if named {
                    "Pending. It counts as spending already. Your balance follows once your bank \
                     finishes the payment."
                } else {
                    "Pending. It counts as spending already. Your balance and the name of the shop \
                     follow once your bank finishes the payment."
                };
                panel.child(
                    row()
                        .mt_4()
                        .px_3()
                        .py(px(11.))
                        .gap(px(11.))
                        .rounded(px(12.))
                        .bg(rgb(t.ink).alpha(0.05))
                        .child(self.icons.marks.symbol("Clock", 18.))
                        .child(t.caption(note).flex_1().min_w_0().text_size(px(13.))),
                )
            });
        if named {
            panel = panel.child(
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
        }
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
                        .when(active, |r| r.bg(rgb(t.active)))
                        .cursor_pointer()
                        .glow(rgb(t.ink).alpha(0.08), 9.)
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
        let panel = panel
            .when_some(editor.error, |panel, error| {
                panel.child(t.caption(error).text_size(px(12.)).mt_2())
            })
            .on_action(cx.listener(move |this, _: &crate::FocusNext, _, cx| {
                if count > 0
                    && let Some(editor) = this.filters.edit.get_mut()
                {
                    editor.cursor = Some((cursor.unwrap_or(selected) + 1) % count);
                    cx.notify();
                }
            }))
            .on_action(cx.listener(move |this, _: &crate::FocusPrevious, _, cx| {
                if count > 0
                    && let Some(editor) = this.filters.edit.get_mut()
                {
                    editor.cursor = Some((cursor.unwrap_or(selected) + count - 1) % count);
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                if choices.is_empty() {
                    return;
                }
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
                if let Some(edit) = this.filters.edit.get_mut() {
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
                .child(veil("category-backdrop", shown, open).on_click(cx.listener(close)))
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
