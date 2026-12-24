//! One button that asks every connection for what is new.
use super::{
    Motion,
    components::{Glow, row},
    screens::overview::fresh_at,
    sidebar::{SidebarHint, label, slot},
    theme::Theme,
};
use crate::{BANKS, Dashboard};
use gpui::{prelude::*, *};
use momoni_services::ConnectionStatus;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// Half a turn, after which the two arrows look the same again.
const TURN: f32 = 0.6;
const STEPS: usize = 36;

#[derive(Default)]
pub(crate) struct Refresh {
    since: Option<Instant>,
    hover: Motion,
}
impl Refresh {
    pub(super) fn moves(&self, reduced: bool) -> bool {
        self.hover.running() || self.since.is_some() && !reduced
    }
}

/// Every step of half a turn, in white and in dark ink.
#[derive(Default)]
pub(super) struct Arrows([Vec<Arc<RenderImage>>; 2]);
impl Arrows {
    pub(super) fn prepare(&mut self, scale: f32, cx: &App) {
        let renderer = cx.svg_renderer();
        let edge = DevicePixels((20. * scale).round() as i32);
        self.0 = ["fff", "121316"].map(|ink| {
            let frame = |step| {
                let angle = 180. * step as f32 / STEPS as f32;
                let svg = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g transform="rotate({angle} 12 12)" fill="none" stroke="#{ink}" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"><path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8 M21 3v5h-5 M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16 M8 16H3v5"/></g></svg>"##
                );
                let tree = renderer.parse_svg(svg.as_bytes()).expect("valid arrows");
                renderer
                    .render_parsed(&tree, SvgSize::ExactSize(size(edge, edge)))
                    .expect("render arrows")
            };
            (0..STEPS).map(frame).collect()
        });
    }

    /// `turn` counts half turns.
    fn at(&self, turn: f32, t: Theme) -> Img {
        let step = (turn.fract() * STEPS as f32) as usize % STEPS;
        img(self.0[t.light() as usize][step].clone()).size(px(20.))
    }
}

/// How long to go on, so that the arrows stop where they started.
fn rest(elapsed: f32) -> f32 {
    (elapsed / TURN).ceil().max(1.) * TURN - elapsed
}

fn outcome(failed: &[&str]) -> Result<String, String> {
    let names = match failed {
        [] => return Ok("Everything is up to date".into()),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    };
    Err(format!(
        "Could not refresh {names}. Settings → Integrations shows why."
    ))
}

impl Dashboard {
    /// Banks, coins and prices, side by side. Nothing here opens a sign-in or
    /// leaves the current page.
    pub(crate) fn refresh_all(&mut self, cx: &mut Context<Self>) {
        if self.refresh.since.is_some()
            || self.guard.locked()
            || self.startup_error.is_some()
            || !self.finance.can_refresh()
        {
            return;
        }
        let mut work = vec![];
        for job in self.finance.refresh_banks() {
            let run = cx.background_spawn(async move { job.run(None) });
            work.push(cx.spawn(async move |this, cx| {
                let done = run.await;
                let _ = this.update(cx, |this, cx| {
                    this.finance.finish(done);
                    cx.notify();
                });
            }));
        }
        let prices = self.finance.refresh_prices();
        work.extend(prices.map(|job| self.run_prices(job, cx)));
        let coins = self.finance.refresh_binance();
        work.extend(coins.map(|job| self.run_binance(job, cx)));
        let since = Instant::now();
        self.refresh.since = Some(since);
        cx.notify();
        cx.spawn(async move |this, cx| {
            for task in work {
                task.await;
            }
            // An automatic check can still be reading. Do not wait forever.
            for _ in 0..60 {
                if !matches!(
                    this.update(cx, |this, _| this.finance.refreshing()),
                    Ok(true)
                ) {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
            }
            let left = rest(since.elapsed().as_secs_f32());
            cx.background_executor()
                .timer(Duration::from_secs_f32(left))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.refresh.since = None;
                this.notify(outcome(&this.not_refreshed()), cx);
            });
        })
        .detach();
    }

    /// What still has a problem.
    fn not_refreshed(&self) -> Vec<&'static str> {
        let links = self.finance.connections().iter().zip(BANKS);
        let mut failed: Vec<_> = links
            .filter(|(link, bank)| {
                bank.provider.is_some()
                    && link.linked()
                    && !matches!(
                        link.status(),
                        ConnectionStatus::Connected | ConnectionStatus::Checking
                    )
            })
            .map(|(_, bank)| bank.name)
            .collect();
        let binance = self.finance.binance();
        if binance.connected && (binance.failed() || binance.paused().is_some()) {
            failed.push("Binance");
        }
        if self.finance.prices_failed() {
            failed.push("prices");
        }
        failed
    }

    /// Above Settings on every page, because it asks for everything. It is not
    /// a page, so it never looks selected.
    pub(super) fn refresh_row(
        &self,
        progress: f32,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        if !self.finance.can_refresh() {
            return None;
        }
        let since = self.refresh.since;
        let hover = self.refresh.hover.value();
        let lit = if since.is_some() { 1. } else { hover };
        let turn = match since {
            _ if self.reduced => 0.,
            Some(since) => since.elapsed().as_secs_f32() / TURN,
            None => hover,
        };
        let name = if since.is_some() {
            "Refreshing…"
        } else {
            "Refresh"
        };
        let hint: SharedString = match self.finance.refreshed_at().and_then(fresh_at) {
            Some(at) => format!("Refresh all  ⌘R  ·  Updated {at}").into(),
            None => "Refresh all  ⌘R".into(),
        };
        let row = row()
            .id("refresh-all")
            .role(Role::Button)
            .aria_label(name)
            .focusable()
            .tab_stop(true)
            .focus_visible(|r| r.bg(rgb(t.active)))
            .h(px(38.))
            .gap_2()
            .rounded(px(10.))
            .glow(rgb(t.ink).alpha(0.05), 10.)
            // After the glow, which places the row in the flow.
            .absolute()
            .bottom(px(42.))
            .left_0()
            .right_0()
            .text_color(rgb(if since.is_some() { t.ink } else { t.muted }))
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .hover(|h| h.text_color(rgb(t.ink)))
            .active(|h| h.opacity(0.7))
            .cursor_pointer()
            .tooltip(move |_, cx| cx.new(|_| SidebarHint(hint.clone(), t)).into())
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                let time = if this.reduced { 0. } else { 0.24 };
                this.refresh.hover.set(*over, time);
                cx.notify();
            }))
            .child(slot(
                div()
                    .opacity(0.62 + 0.38 * lit)
                    .child(self.icons.arrows.at(turn, t)),
            ))
            .when(progress > 0., |r| r.child(label(name, progress)))
            .on_click(cx.listener(|this, _, _, cx| this.refresh_all(cx)));
        Some(row)
    }
}

#[cfg(test)]
mod tests {
    use super::{TURN, outcome, rest};

    #[test]
    fn the_arrows_finish_their_turn() {
        for elapsed in [0., 0.1, 0.59, 0.61, 7.3] {
            let turns = (elapsed + rest(elapsed)) / TURN;
            assert!(turns > 0.99 && (turns - turns.round()).abs() < 1e-3);
        }
    }

    #[test]
    fn the_result_names_what_failed() {
        assert_eq!(outcome(&[]).unwrap(), "Everything is up to date");
        for (failed, names) in [
            (&["Revolut"][..], "Revolut"),
            (&["Revolut", "prices"], "Revolut and prices"),
            (
                &["Revolut", "Binance", "prices"],
                "Revolut, Binance and prices",
            ),
        ] {
            let text = outcome(failed).unwrap_err();
            assert!(text.starts_with(&format!("Could not refresh {names}. ")));
        }
    }
}
