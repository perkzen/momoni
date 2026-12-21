//! Shared popovers for the Spending and Transactions filters.
use super::{Dashboard, Filters, NaiveDate, Page, Theme, row};
use crate::ui::Motion;
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Account,
    Month,
    Category,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Value {
    Account(Option<(usize, usize)>),
    Month(Option<NaiveDate>),
    Category(Option<&'static str>),
}

impl Value {
    fn kind(self) -> Kind {
        match self {
            Self::Account(_) => Kind::Account,
            Self::Month(_) => Kind::Month,
            Self::Category(_) => Kind::Category,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Account(_) => "Wallet",
            Self::Month(_) => "Calendar",
            Self::Category(name) => name.unwrap_or("Tags"),
        }
    }

    fn apply(self, filters: &mut Filters) {
        filters.edit = None;
        filters.more = 0;
        filters.spending.selection = None;
        filters.spending.clear_hover();
        match self {
            Self::Account(account) => filters.account = account,
            Self::Month(month) => filters.month = month,
            Self::Category(category) => filters.category = category.map(str::to_owned),
        }
    }
}

#[derive(Default)]
pub(super) struct Menu {
    kind: Option<Kind>,
    cursor: usize,
    motion: Motion,
    scroll: ScrollHandle,
    triggers: [Rc<Cell<Bounds<Pixels>>>; 3],
}

impl Menu {
    pub(super) fn running(&self) -> bool {
        self.motion.running()
    }

    pub(super) fn is_open(&self) -> bool {
        self.motion.to == 1.
    }

    pub(super) fn close(&mut self, animate: bool) {
        if self.is_open() || !animate {
            self.motion.set(false, if animate { 0.095 } else { 0. });
        }
    }

    fn open(&mut self, kind: Kind, selected: usize, animate: bool) {
        if self.kind != Some(kind) {
            self.motion = Motion::default();
        }
        self.kind = Some(kind);
        self.cursor = selected;
        self.scroll = ScrollHandle::new();
        self.scroll.scroll_to_item(selected);
        self.motion.set(true, if animate { 0.165 } else { 0. });
    }

    fn step(&mut self, key: &str, count: usize) {
        self.cursor = match key {
            "home" => 0,
            "end" => count - 1,
            "up" => (self.cursor + count - 1) % count,
            "down" => (self.cursor + 1) % count,
            _ => return,
        };
        self.scroll.scroll_to_item(self.cursor);
    }
}

impl Dashboard {
    fn pick(&mut self, current: Value, value: Value, keyboard: bool, cx: &mut Context<Self>) {
        let animate = !keyboard && !self.reduced;
        if value != current {
            if self.page == Page::Spending {
                self.filters.spending.change_filter(animate);
            }
            value.apply(&mut self.filters);
        }
        self.filters.menu.close(animate);
        cx.notify();
    }

    fn select_icon(&self, value: Value, t: Theme) -> Div {
        match value {
            Value::Account(Some((i, _))) => {
                self.icons
                    .marks
                    .tile_size(crate::BANKS[i].name, "Other", t, 19.)
            }
            _ => row()
                .size(px(19.))
                .justify_center()
                .child(self.icons.marks.symbol(value.icon(), 16.)),
        }
    }

    pub(super) fn filter_select(
        &self,
        t: Theme,
        selected: Value,
        options: Vec<(Value, String)>,
        cx: &mut Context<Self>,
    ) -> Div {
        let kind = selected.kind();
        let id = kind as usize;
        let menu = &self.filters.menu;
        let open = menu.kind == Some(kind) && menu.is_open();
        let current = options
            .iter()
            .position(|(v, _)| *v == selected)
            .unwrap_or(0);
        let spending = self.page == Page::Spending;
        let label = match selected {
            Value::Month(Some(date)) if !spending => date.format("%b %Y").to_string(),
            Value::Category(None) => "Category".into(),
            _ => options[current].1.clone(),
        };
        let filtered = !spending && current > 0;
        let frame = menu.triggers[id].clone();
        let count = options.len();
        let cursor = menu.cursor.min(count - 1);
        let highlighted = options[cursor].0;
        let trigger = row()
            .id(("filter", id))
            .relative()
            .focusable()
            .tab_stop(true)
            .role(Role::ComboBox)
            .aria_label(match kind {
                Kind::Account => "Account",
                Kind::Month => "Period",
                Kind::Category => "Category",
            })
            .aria_value(label.clone())
            .aria_expanded(open)
            .focus_visible(|s| s.border_color(rgb(t.muted)))
            .cursor_pointer()
            .h(px(38.))
            .gap(px(7.))
            .px(px(if spending { 13. } else { 11. }))
            .rounded(px(if spending { 19. } else { 10. }))
            .border_1()
            .border_color(rgb(if open { t.muted } else { t.rule }))
            .bg(rgb(if open || filtered { t.active } else { t.rail }))
            .hover(|s| s.bg(rgb(t.active)))
            .active(|s| s.opacity(0.78))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .when(spending, |r| r.child(self.select_icon(selected, t)))
            .child(div().truncate().child(label))
            .child(
                self.icons
                    .marks
                    .symbol(if open { "ChevronUp" } else { "Chevron" }, 14.),
            )
            .child(
                canvas(move |bounds, _, _| frame.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
                    .size_full(),
            )
            .on_click(cx.listener(move |this, click: &ClickEvent, _, cx| {
                let keyboard = matches!(click, ClickEvent::Keyboard(_));
                if open && keyboard {
                    this.pick(selected, highlighted, true, cx);
                    return;
                }
                this.filters.edit = None;
                this.filters.spending.clear_hover();
                if open {
                    this.filters.menu.close(!this.reduced);
                } else {
                    this.filters
                        .menu
                        .open(kind, current, !this.reduced && !keyboard);
                }
                cx.notify()
            }))
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, _, cx| {
                match ev.keystroke.key.as_str() {
                    key @ ("up" | "down" | "home" | "end") => {
                        if !open {
                            this.filters.menu.open(kind, current, false);
                        }
                        if open || matches!(key, "home" | "end") {
                            this.filters.menu.step(key, count);
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify()
            }));
        let control = div().relative().flex_shrink_0().child(trigger);
        if menu.kind != Some(kind) || (!open && !menu.running()) {
            return control;
        }
        let progress = menu.motion.value();
        let width = match kind {
            Kind::Account => 232.,
            Kind::Month => 190.,
            Kind::Category => 205.,
        };
        let items = options
            .into_iter()
            .enumerate()
            .map(|(index, (value, label))| {
                let checked = index == current;
                row()
                    .id(("filter-item", index))
                    .role(Role::ListBoxOption)
                    .aria_label(label.clone())
                    .aria_selected(checked)
                    .when(cursor == index, |r| {
                        r.aria_active_descendant().bg(rgb(t.active))
                    })
                    .h(px(35.))
                    .w_full()
                    .px_2()
                    .gap_2()
                    .rounded(px(7.))
                    .text_size(px(13.))
                    .cursor_pointer()
                    .active(|s| s.opacity(0.72))
                    .when(checked, |r| r.font_weight(FontWeight::MEDIUM))
                    .when(kind != Kind::Month, |r| r.child(self.select_icon(value, t)))
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .when(checked, |r| r.child(self.icons.marks.symbol("Check", 16.)))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if open && this.filters.menu.cursor != index {
                            this.filters.menu.cursor = index;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if open {
                            this.pick(selected, value, false, cx)
                        }
                    }))
            });
        let panel = div()
            .id(("popover", id))
            .role(Role::ListBox)
            .occlude()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .w(px(width))
            .bg(rgb(if t.paper == 0xffffff {
                t.paper
            } else {
                0x222225
            }))
            .border_1()
            .border_color(rgb(t.ink).alpha(0.12))
            .rounded(px(13.))
            .shadow_lg()
            .p(px(5.))
            .opacity(progress)
            .child(
                div()
                    .id(("options", id))
                    .max_h(px(305.))
                    .overflow_y_scroll()
                    .track_scroll(&menu.scroll)
                    .children(items),
            )
            .on_mouse_down_out(cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                let menu = &mut this.filters.menu;
                if !open || menu.triggers[id].get().contains(&ev.position) {
                    return;
                }
                let another = menu
                    .triggers
                    .iter()
                    .take(if spending { 2 } else { 3 })
                    .any(|frame| frame.get().contains(&ev.position));
                menu.close(!this.reduced && !another);
                if !another {
                    cx.stop_propagation();
                }
                cx.notify();
            }));
        let align_left = !spending && kind == Kind::Account;
        control.child(
            div()
                .absolute()
                .when(align_left, |r| r.left_0())
                .when(!align_left, |r| r.right_0())
                .top(px(39. + progress * 6.))
                .size(px(0.))
                .child(
                    deferred(
                        anchored()
                            .anchor(if align_left {
                                Anchor::TopLeft
                            } else {
                                Anchor::TopRight
                            })
                            .snap_to_window_with_margin(px(10.))
                            .child(panel),
                    )
                    .priority(1),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Filters, Kind, Menu, Value};

    #[test]
    fn navigation_wraps_without_changing_the_selection() {
        let mut menu = Menu::default();
        menu.open(Kind::Month, 0, false);
        menu.step("up", 4);
        assert_eq!(menu.cursor, 3);
        menu.step("down", 4);
        assert_eq!(menu.cursor, 0);
        menu.step("end", 4);
        assert_eq!(menu.cursor, 3);
        menu.step("home", 4);
        assert_eq!(menu.cursor, 0);
        menu.close(false);
        assert!(!menu.is_open());
        menu.open(Kind::Account, 1, false);
        assert_eq!(menu.cursor, 1);
        assert!(!menu.running());
    }

    #[test]
    fn changing_a_filter_resets_the_drill_down_but_keeps_other_filters() {
        let mut filters = Filters {
            account: Some((0, 1)),
            more: 20,
            ..Default::default()
        };
        filters.spending.selection = Some(Default::default());
        Value::Category(Some("Dining")).apply(&mut filters);
        assert_eq!(filters.account, Some((0, 1)));
        assert_eq!(filters.category.as_deref(), Some("Dining"));
        assert!(filters.spending.selection.is_none());
        assert_eq!(filters.more, 0);
        Value::Category(None).apply(&mut filters);
        assert!(filters.category.is_none());
    }
}
