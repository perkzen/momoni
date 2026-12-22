//! Step into part of the chart, list its purchases, and step back out.
use super::{Dashboard, Report, Selection, Theme, money, row};
use crate::BANKS;
use gpui::{prelude::*, *};

/// One step into the chart, with what is needed to return to the previous one.
pub(super) struct Level {
    pub(super) scope: Selection,
    scroll: Point<Pixels>,
    band: Option<(f32, f32)>,
}

/// The vertical span of the ribbon that the chart zooms into or out of.
#[derive(Clone, Copy)]
pub(super) enum Camera {
    In(f32, f32),
    Out(f32, f32),
}

impl Camera {
    /// Scale and offset of the chart while `left` of the zoom remains.
    pub(super) fn view(self, height: f32, left: f32) -> (f32, f32) {
        let (scale, offset) = match self {
            Self::In(top, width) => {
                let scale = (width / height).max(0.12);
                (scale, top + (width - height * scale) * 0.5)
            }
            Self::Out(top, width) => {
                let scale = (height / width.max(1.)).clamp(1., 5.);
                (scale, height * 0.5 - scale * (top + width * 0.5))
            }
        };
        (1. + (scale - 1.) * left, offset * left)
    }
}

impl super::State {
    pub(super) fn scope(&self) -> Selection {
        self.path
            .last()
            .map(|l| l.scope.clone())
            .unwrap_or_default()
    }

    fn zoom(&mut self, camera: Option<Camera>, animate: bool) {
        self.clear_hover();
        self.camera = camera;
        self.previous_height = self.height.get();
        self.zoom.set(true, 0.);
        self.zoom.set(false, if animate { 0.26 } else { 0. });
    }

    /// A category or account change can leave nothing to show at this level.
    pub(super) fn step_out_quietly(&mut self) {
        self.path.pop();
        self.camera = None;
    }
}

impl Dashboard {
    pub(super) fn drill(
        &mut self,
        scope: Selection,
        band: Option<(f32, f32)>,
        animate: bool,
        cx: &mut Context<Self>,
    ) {
        if self.filters.spending.scope() == scope {
            return;
        }
        self.filters.dismiss();
        self.filters.more = 0;
        let animate = animate && !self.reduced;
        let state = &mut self.filters.spending;
        state.path.push(Level {
            scope,
            scroll: state.scroll.offset(),
            band,
        });
        state.scroll.set_offset(Point::default());
        state.zoom(band.map(|(top, w)| Camera::In(top, w)), animate);
        cx.notify();
    }

    /// Return to a level of the path. Zero is all spending.
    pub(super) fn spending_level(&mut self, level: usize, animate: bool) {
        self.filters.dismiss();
        self.filters.more = 0;
        let animate = animate && !self.reduced;
        let state = &mut self.filters.spending;
        if level >= state.path.len() {
            return;
        }
        let left = state.path.drain(level..).next().expect("level in path");
        state.scroll.set_offset(left.scroll);
        state.zoom(left.band.map(|(top, w)| Camera::Out(top, w)), animate);
    }

    pub(in crate::ui) fn spending_back(&mut self, animate: bool) {
        if let Some(level) = self.filters.spending.path.len().checked_sub(1) {
            self.spending_level(level, animate);
        }
    }

    pub(super) fn breadcrumb(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let path = &self.filters.spending.path;
        let mut names = vec!["All spending".to_string()];
        let root = Selection::default();
        for (i, level) in path.iter().enumerate() {
            let parent = if i == 0 { &root } else { &path[i - 1].scope };
            names.push(level.scope.step(parent));
        }
        let last = names.len() - 1;
        row()
            .mb_2()
            .ml(px(-6.))
            .gap(px(2.))
            .text_size(px(13.))
            .child(
                row()
                    .id("spending-back")
                    .size(px(28.))
                    .justify_center()
                    .flex_shrink_0()
                    .rounded_full()
                    .cursor_pointer()
                    .role(Role::Button)
                    .aria_label("Back")
                    .focusable()
                    .tab_stop(true)
                    .hover(|r| r.bg(rgb(t.ink).alpha(0.07)))
                    .focus_visible(|r| r.bg(rgb(t.ink).alpha(0.07)))
                    .active(|r| r.opacity(0.7))
                    .child(self.icons.marks.symbol("Back", 16.))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        this.spending_back(!matches!(ev, ClickEvent::Keyboard(_)));
                        cx.notify();
                    })),
            )
            .children(names.into_iter().enumerate().map(|(i, name)| {
                row()
                    .min_w_0()
                    .when(i > 0, |r| {
                        r.child(t.caption("/").text_size(px(13.)).opacity(0.5))
                    })
                    .child(
                        div()
                            .id(("crumb", i))
                            .px(px(6.))
                            .py(px(3.))
                            .min_w_0()
                            .truncate()
                            .rounded(px(6.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(name)
                            .when(i < last, |r| {
                                r.text_color(rgb(t.muted))
                                    .cursor_pointer()
                                    .hover(|r| r.text_color(rgb(t.ink)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.spending_level(i, true);
                                        cx.notify();
                                    }))
                            }),
                    )
            }))
    }

    pub(super) fn purchases(&self, data: &Report, t: Theme, cx: &mut Context<Self>) -> Div {
        let month = data.key.period.month;
        let scope = data.key.scope.clone();
        let count = data.purchases.len();
        let limit = 30 + self.filters.more;
        let mut list = crate::ui::components::card(t).mt_4().p_3().child(
            row()
                .justify_between()
                .gap_3()
                .pb_2()
                .px_2()
                .child(
                    row()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Transactions"),
                        )
                        .child(t.caption(count.to_string())),
                )
                .child(
                    t.caption("Open in Transactions →")
                        .text_size(px(13.))
                        .id("open-transactions")
                        .cursor_pointer()
                        .hover(|r| r.text_color(rgb(t.ink)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.show_spending(Some(month), scope.clone(), cx)
                        })),
                ),
        );
        if let Some(e) = self.filters.error {
            list = list.child(t.caption(e).px_2());
        }
        for (n, item) in data.purchases.iter().take(limit).enumerate() {
            let id = (item.bank, item.slot, item.id.clone());
            let editing = self.filters.edit.as_ref() == Some(&id);
            let account = format!("{}  {}", BANKS[item.bank].name, item.account);
            list = list.child(
                row()
                    .id(("purchase", n))
                    .h(px(58.))
                    .px_2()
                    .gap_3()
                    .rounded(px(10.))
                    .cursor_pointer()
                    .when(editing, |r| r.bg(rgb(t.ink).alpha(0.055)))
                    .hover(|r| r.bg(rgb(t.ink).alpha(0.055)))
                    .child(
                        self.icons
                            .marks
                            .tile_size(&item.name, &item.category, t, 34.),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(item.label.clone()),
                            )
                            .child(
                                t.caption(format!(
                                    "{}  ·  {}",
                                    item.date.format("%a, %-d %b"),
                                    item.category
                                ))
                                .truncate()
                                .text_size(px(12.5)),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_right()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(money(item.cents)),
                            )
                            .child(t.caption(account).text_size(px(12.))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filters.edit = (!editing).then(|| id.clone());
                        this.filters.error = None;
                        cx.notify();
                    })),
            );
            if editing {
                list = list.child(
                    div()
                        .px_2()
                        .when(item.title != item.label, |d| {
                            d.child(t.caption(item.title.clone()).text_size(px(13.)).mt_2())
                        })
                        .child(self.category_editor(
                            t,
                            (item.bank, item.slot, &item.title),
                            true,
                            &item.category,
                            cx,
                        )),
                );
            }
        }
        list.when(count > limit, |d| {
            d.child(
                div().flex().child(
                    t.button(false)
                        .id("more-purchases")
                        .mt_4()
                        .child("Show more")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.filters.more += 30;
                            cx.notify();
                        })),
                ),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Camera;

    #[test]
    fn camera_starts_on_the_ribbon_and_ends_at_rest() {
        let (scale, offset) = Camera::In(100., 80.).view(400., 1.);
        assert_eq!((offset, offset + scale * 400.), (100., 180.));
        let (scale, offset) = Camera::Out(100., 80.).view(400., 1.);
        assert_eq!((offset + scale * 100., offset + scale * 180.), (0., 400.));
        assert_eq!(Camera::Out(100., 0.).view(400., 1.).0, 5.);
        for camera in [Camera::In(100., 80.), Camera::Out(100., 80.)] {
            assert_eq!(camera.view(400., 0.), (1., 0.));
        }
    }
}
