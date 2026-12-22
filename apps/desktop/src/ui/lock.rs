//! The lock screen, the PIN dialogs and the Security section of Settings.
use super::{
    components::{card, mark, row, section},
    motion::Motion,
    theme::Theme,
};
use crate::{Dashboard, touch_id};
use gpui::{prelude::*, *};
use momoni_services::lock::{AppLock, DIGITS, LockJob, Reply};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant, SystemTime},
};

const IDLE: Duration = Duration::from_secs(300);
const TICK: Duration = Duration::from_secs(5);

/// When Momoni was last used. `Instant` stops while the Mac sleeps and the
/// clock can be changed, so the longer of the two counts.
#[derive(Clone, Copy)]
struct Moment(Instant, SystemTime);
impl Moment {
    fn now() -> Self {
        Self(Instant::now(), SystemTime::now())
    }
    fn idle(self, now: Self) -> Duration {
        let clock = now.1.duration_since(self.1).unwrap_or_default();
        now.0.saturating_duration_since(self.0).max(clock)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// Confirm the current PIN, then continue with a new one or turn it off.
    Current {
        remove: bool,
    },
    New,
    Repeat,
}

/// Digits typed so far, on the lock screen or in a dialog.
#[derive(Default)]
struct Entry {
    pin: String,
    message: Option<String>,
    shake: Motion,
}
impl Entry {
    fn reject(&mut self, message: impl Into<String>, reduced: bool) {
        self.pin.clear();
        self.message = Some(message.into());
        self.shake.set(true, 0.);
        self.shake.set(false, if reduced { 0. } else { 0.36 });
    }
}

struct Dialog {
    step: Step,
    first: String,
    entry: Entry,
}

pub(crate) struct Guard {
    lock: AppLock,
    used: Rc<Cell<Moment>>,
    biometrics: bool,
    /// Touch ID appears by itself once per lock.
    prompted: bool,
    prompt: Option<(touch_id::Prompt, Task<()>)>,
    entry: Entry,
    focus: Option<FocusHandle>,
    dialog: Option<Dialog>,
    error: Option<&'static str>,
    pin_switch: Motion,
    touch_switch: Motion,
}

impl Default for Guard {
    fn default() -> Self {
        Self {
            lock: AppLock::default(),
            used: Rc::new(Cell::new(Moment::now())),
            biometrics: false,
            prompted: false,
            prompt: None,
            entry: Entry::default(),
            focus: None,
            dialog: None,
            error: None,
            pin_switch: Motion::default(),
            touch_switch: Motion::default(),
        }
    }
}

impl Guard {
    pub(crate) fn saved() -> (Self, LockJob) {
        let (lock, job) = AppLock::saved();
        let guard = Self {
            lock,
            biometrics: touch_id::available(),
            ..Default::default()
        };
        (guard, job)
    }
    pub(crate) fn locked(&self) -> bool {
        self.lock.locked()
    }
    pub(super) fn animating(&self) -> bool {
        self.entry.shake.running()
            || self.pin_switch.running()
            || self.touch_switch.running()
            || self
                .dialog
                .as_ref()
                .is_some_and(|d| d.entry.shake.running())
    }
    /// Escape closes a PIN dialog before anything behind it.
    pub(super) fn close_dialog(&mut self) -> bool {
        self.dialog.take().is_some()
    }
    fn sync_switches(&mut self, animate: bool) {
        let time = if animate { 0.16 } else { 0. };
        for (switch, on) in [
            (&mut self.pin_switch, self.lock.enabled()),
            (&mut self.touch_switch, self.lock.touch_id()),
        ] {
            if switch.to != f32::from(on) {
                switch.set(on, time);
            }
        }
    }
}

fn unix() -> i64 {
    chrono::Utc::now().timestamp()
}

fn wait_text(seconds: i64) -> String {
    if seconds >= 60 {
        format!(
            "Too many wrong PINs. Try again in {}:{:02}.",
            seconds / 60,
            seconds % 60
        )
    } else {
        format!("Too many wrong PINs. Try again in {seconds} s.")
    }
}

/// The digit typed on any keyboard layout, including the number pad.
fn digit(key: &Keystroke) -> Option<char> {
    let m = &key.modifiers;
    if m.platform || m.control || m.alt || m.function {
        return None;
    }
    [key.key_char.as_deref(), Some(key.key.as_str())]
        .into_iter()
        .flatten()
        .find_map(|text| match text.as_bytes() {
            [b @ b'0'..=b'9'] => Some(*b as char),
            _ => None,
        })
}

impl Dashboard {
    /// Run a lock task away from the interface and apply its result.
    pub(crate) fn run_lock(
        &mut self,
        job: Option<LockJob>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Reply, &mut Context<Self>) + 'static,
    ) {
        let Some(job) = job else { return };
        let work = cx.background_spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let reply = this.guard.lock.finish(result);
                done(this, reply, cx);
                let animate = !this.reduced && !this.guard.locked();
                this.guard.sync_switches(animate);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Read the saved lock, then watch for time without use.
    pub(crate) fn start_guard(&mut self, job: LockJob, cx: &mut Context<Self>) {
        self.run_lock(Some(job), cx, |this, _, cx| {
            this.guard.used.set(Moment::now());
            this.guard.sync_switches(false);
            this.count_down(cx);
            this.offer_touch_id(cx);
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this
                    .update(cx, |this, cx| {
                        if this.lock_when_idle() {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    /// Hide everything behind the lock screen. False when no PIN is set.
    pub(crate) fn lock_now(&mut self) -> bool {
        if !self.guard.lock.lock() {
            return false;
        }
        self.overlay = None;
        self.filters.dismiss();
        self.overview.clear_hover();
        let guard = &mut self.guard;
        guard.dialog = None;
        guard.prompt = None;
        guard.prompted = false;
        guard.error = None;
        guard.entry = Entry::default();
        true
    }

    pub(crate) fn lock_when_idle(&mut self) -> bool {
        self.guard.used.get().idle(Moment::now()) >= IDLE && self.lock_now()
    }

    fn unlocked(&mut self) {
        let guard = &mut self.guard;
        guard.used.set(Moment::now());
        guard.entry = Entry::default();
        guard.focus = None;
        guard.prompt = None;
        self.transition = (!self.reduced).then(Instant::now);
    }

    /// Show Touch ID by itself once for each lock, when Momoni is in front.
    pub(crate) fn offer_touch_id(&mut self, cx: &mut Context<Self>) {
        let active = cx.active_window().is_some();
        if active && self.guard.locked() && !self.guard.prompted && self.can_use_touch_id() {
            self.unlock_with_touch_id(cx);
        }
    }

    fn can_use_touch_id(&self) -> bool {
        self.guard.lock.touch_id() && self.guard.biometrics
    }

    fn unlock_with_touch_id(&mut self, cx: &mut Context<Self>) {
        let epoch = self.guard.lock.epoch();
        self.guard.prompted = true;
        self.ask(touch_id::fingerprint("unlock"), cx, move |this, yes, _| {
            if yes && this.guard.lock.approve(epoch) {
                this.unlocked();
            }
        });
    }

    fn ask(
        &mut self,
        (prompt, answer): (touch_id::Prompt, futures_channel::oneshot::Receiver<bool>),
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, bool, &mut Context<Self>) + 'static,
    ) {
        let task = cx.spawn(async move |this, cx| {
            let yes = answer.await.unwrap_or(false);
            let _ = this.update(cx, |this, cx| {
                done(this, yes, cx);
                cx.notify();
            });
        });
        self.guard.prompt = Some((prompt, task));
    }

    /// The Mac's owner can always get back in. The lock is then removed.
    fn forgot_pin(&mut self, cx: &mut Context<Self>) {
        let epoch = self.guard.lock.epoch();
        let ask = touch_id::owner("reset the app lock");
        self.ask(ask, cx, move |this, yes, cx| {
            if yes && !this.guard.lock.busy() && this.guard.lock.approve(epoch) {
                this.unlocked();
                this.navigate(false);
                this.remove_lock(cx);
            }
        });
    }

    fn remove_lock(&mut self, cx: &mut Context<Self>) {
        let job = self.guard.lock.remove();
        self.run_lock(job, cx, |this, reply, _| {
            if let Reply::Failed(error) = reply {
                this.guard.error = Some(error);
            }
        });
    }

    fn set_touch_id(&mut self, on: bool, cx: &mut Context<Self>) {
        self.guard.error = None;
        let save = move |this: &mut Self, cx: &mut Context<Self>| {
            let job = this.guard.lock.set_touch_id(on);
            this.run_lock(job, cx, |this, reply, _| {
                if let Reply::Failed(error) = reply {
                    this.guard.error = Some(error);
                }
            });
        };
        if !on {
            return save(self, cx);
        }
        // Prove that the sensor works before relying on it.
        let ask = touch_id::fingerprint("turn on Touch ID");
        self.ask(ask, cx, move |this, yes, cx| {
            if yes {
                save(this, cx);
            }
        });
    }

    fn open_pin(&mut self, step: Step) {
        self.guard.error = None;
        self.guard.focus = None;
        self.guard.dialog = Some(Dialog {
            step,
            first: String::new(),
            entry: Entry::default(),
        });
    }

    fn type_pin(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let checking = self.guard.locked()
            || matches!(
                self.guard.dialog,
                Some(Dialog {
                    step: Step::Current { .. },
                    ..
                })
            );
        if self.guard.lock.busy() || checking && self.guard.lock.wait(unix()) > 0 {
            return;
        }
        let entry = match &mut self.guard.dialog {
            Some(dialog) => &mut dialog.entry,
            None => &mut self.guard.entry,
        };
        if event.keystroke.key == "backspace" {
            entry.pin.pop();
        } else if let Some(digit) = digit(&event.keystroke) {
            entry.message = None;
            entry.pin.push(digit);
        } else {
            return;
        }
        cx.notify();
        if entry.pin.len() < DIGITS {
            return;
        }
        let pin = entry.pin.clone();
        if checking {
            self.check_pin(pin, cx);
        } else {
            self.choose_pin(pin, cx);
        }
    }

    fn check_pin(&mut self, pin: String, cx: &mut Context<Self>) {
        let locked = self.guard.locked();
        let job = self.guard.lock.check(pin, unix());
        self.run_lock(job, cx, move |this, reply, cx| {
            let reduced = this.reduced;
            let step = this.guard.dialog.as_ref().map(|d| d.step);
            match reply {
                Reply::Correct => match step {
                    Some(Step::Current { remove: true }) => {
                        this.guard.dialog = None;
                        this.remove_lock(cx);
                    }
                    Some(Step::Current { remove: false }) => this.open_pin(Step::New),
                    _ if locked => this.unlocked(),
                    // The dialog was closed during the check.
                    _ => {}
                },
                Reply::Wrong | Reply::Stale | Reply::Failed(_) => {
                    let message = match reply {
                        Reply::Failed(error) => error,
                        Reply::Wrong => "Wrong PIN",
                        _ => "Enter your PIN again",
                    };
                    let entry = match &mut this.guard.dialog {
                        Some(dialog) => &mut dialog.entry,
                        None => &mut this.guard.entry,
                    };
                    entry.reject(message, reduced);
                    this.count_down(cx);
                }
                Reply::Ready => {}
            }
        });
    }

    fn choose_pin(&mut self, pin: String, cx: &mut Context<Self>) {
        let reduced = self.reduced;
        let Some(dialog) = &mut self.guard.dialog else {
            return;
        };
        if dialog.step == Step::New {
            dialog.first = pin;
            dialog.step = Step::Repeat;
            dialog.entry = Entry::default();
            return;
        }
        if dialog.first != pin {
            dialog.first.clear();
            dialog.step = Step::New;
            dialog
                .entry
                .reject("The PINs didn’t match. Start again.", reduced);
            return;
        }
        let job = self.guard.lock.create(pin);
        self.run_lock(job, cx, move |this, reply, _| match reply {
            Reply::Failed(error) => {
                if let Some(dialog) = &mut this.guard.dialog {
                    dialog.entry.reject(error, reduced);
                }
            }
            _ => {
                this.guard.dialog = None;
                this.guard.biometrics = touch_id::available();
            }
        });
    }

    /// Redraw the remaining time once a second.
    fn count_down(&mut self, cx: &mut Context<Self>) {
        if self.guard.lock.wait(unix()) == 0 {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let left = this.update(cx, |this, cx| {
                    cx.notify();
                    this.guard.lock.wait(unix())
                });
                if left.unwrap_or(0) == 0 {
                    break;
                }
            }
        })
        .detach();
    }

    /// Notes every pointer and key event, wherever it lands.
    pub(super) fn activity_watch(&self) -> impl IntoElement + use<> {
        let used = self.guard.used.clone();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                fn watch<E: MouseEvent>(
                    used: &Rc<Cell<Moment>>,
                    window: &mut Window,
                    behind: bool,
                ) {
                    let used = used.clone();
                    window.on_mouse_event(move |_: &E, phase, window, _| {
                        if !behind && !window.is_window_active() {
                            return;
                        }
                        // After a long break the lock decides first.
                        let now = Moment::now();
                        if phase == DispatchPhase::Capture && used.get().idle(now) < IDLE {
                            used.set(now);
                        }
                    });
                }
                // macOS reports movement even under another app's window.
                watch::<MouseMoveEvent>(&used, window, false);
                watch::<MouseDownEvent>(&used, window, true);
                watch::<ScrollEvent>(&used, window, true);
            },
        )
        .absolute()
        .size_0()
    }

    pub(crate) fn note_key(&mut self) {
        let now = Moment::now();
        if self.guard.used.get().idle(now) < IDLE {
            self.guard.used.set(now);
        }
    }

    /// The whole window while locked. Nothing behind it is drawn.
    pub(super) fn lock_screen(
        &mut self,
        t: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        self.lock_when_idle();
        if !self.guard.locked() {
            return None;
        }
        let root = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(rgb(t.paper))
            .text_color(rgb(t.ink))
            .text_size(px(15.))
            .child(self.backdrop.render(t, cx));
        // The first read takes a moment. Show nothing that would flash.
        if self.guard.lock.unread() {
            return Some(root);
        }
        let focus = self.pin_focus(window, cx);
        let unreadable = self.guard.lock.unreadable();
        let touch = self.can_use_touch_id();
        let wait = self.guard.lock.wait(unix());
        let column = div()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .child(
                row()
                    .size(px(68.))
                    .justify_center()
                    .rounded(px(20.))
                    .bg(rgb(t.rail))
                    .border_1()
                    .border_color(rgb(t.ink).alpha(0.09))
                    .shadow_md()
                    .child(mark()),
            )
            .child(
                div()
                    .mt_6()
                    .text_size(px(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Momoni is locked"),
            );
        let column = if let Some(reason) = unreadable {
            column
                .child(t.caption(reason).mt_2())
                .child(
                    t.button(true)
                        .id("retry-lock")
                        .mt_6()
                        .child("Try again")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let job = this.guard.lock.reload();
                            this.run_lock(job, cx, |this, _, _| {
                                if !this.guard.locked() {
                                    this.unlocked();
                                }
                            });
                        })),
                )
                .child(
                    text_button(t, "reset-lock", "Reset with your Mac password")
                        .on_click(cx.listener(|this, _, _, cx| this.forgot_pin(cx))),
                )
        } else {
            column
                .child(t.caption("Enter your PIN").mt_2())
                .child(self.dots(&self.guard.entry, t).mt_6())
                .child(self.notice(&self.guard.entry, wait, t))
                .when(touch, |d| {
                    d.child(
                        t.button(false)
                            .id("touch-id")
                            .role(Role::Button)
                            .aria_label("Use Touch ID")
                            .flex()
                            .items_center()
                            .gap_2()
                            .mt_2()
                            .child(self.icons.marks.symbol("Fingerprint", 17.))
                            .child("Use Touch ID")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.unlock_with_touch_id(cx);
                            })),
                    )
                })
                .child(
                    text_button(t, "forgot-pin", "Forgot PIN?")
                        .on_click(cx.listener(|this, _, _, cx| this.forgot_pin(cx))),
                )
        };
        Some(
            root.track_focus(&focus)
                .on_key_down(cx.listener(|this, event, _, cx| this.type_pin(event, cx)))
                .child(column),
        )
    }

    fn pin_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) -> FocusHandle {
        let focus = self.guard.focus.get_or_insert_with(|| cx.focus_handle());
        if !focus.is_focused(window) {
            focus.focus(window, cx);
        }
        focus.clone()
    }

    fn dots(&self, entry: &Entry, t: Theme) -> Div {
        // Three quick swings that die out.
        let left = entry.shake.value();
        let swing = (left * std::f32::consts::PI * 6.).sin() * left * 9.;
        let busy = self.guard.lock.busy();
        row()
            .relative()
            .left(px(swing))
            .gap(px(15.))
            .when(busy, |d| d.opacity(0.55))
            .children((0..DIGITS).map(|i| {
                let full = i < entry.pin.len();
                div()
                    .size(px(13.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(t.ink).alpha(if full { 1. } else { 0.32 }))
                    .when(full, |d| d.bg(rgb(t.ink)))
            }))
    }

    /// A fixed line, so nothing moves when a message appears.
    fn notice(&self, entry: &Entry, wait: i64, t: Theme) -> Div {
        let text = if wait > 0 {
            Some(wait_text(wait))
        } else {
            entry.message.clone()
        };
        row()
            .h(px(20.))
            .my_4()
            .text_size(px(13.))
            .text_color(rgb(if t.light() { 0xbd3535 } else { 0xff8585 }))
            .children(text)
    }

    pub(super) fn pin_dialog(
        &mut self,
        t: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let step = self.guard.dialog.as_ref()?.step;
        let focus = self.pin_focus(window, cx);
        let dialog = self.guard.dialog.as_ref()?;
        let wait = match step {
            Step::Current { .. } => self.guard.lock.wait(unix()),
            _ => 0,
        };
        let changing = self.guard.lock.enabled();
        let (title, detail) = match step {
            Step::Current { remove: true } => ("Turn off app lock", "Enter your PIN"),
            Step::Current { remove: false } => ("Change PIN", "Enter your current PIN"),
            Step::New if changing => ("Change PIN", "Choose a new 6-digit PIN"),
            Step::New => ("Create a PIN", "Choose 6 digits to unlock Momoni"),
            Step::Repeat => ("Repeat the PIN", "Enter the same 6 digits again"),
        };
        let panel = div()
            .occlude()
            .track_focus(&focus)
            .on_key_down(cx.listener(|this, event, _, cx| this.type_pin(event, cx)))
            // Tab has nowhere to go inside this dialog.
            .on_action(|_: &crate::FocusNext, _, _| {})
            .on_action(|_: &crate::FocusPrevious, _, _| {})
            .w(px(360.))
            .px_6()
            .pt_6()
            .pb_4()
            .flex()
            .flex_col()
            .items_center()
            .bg(rgb(t.rail))
            .border_1()
            .border_color(rgb(t.rule))
            .rounded(px(20.))
            .shadow_lg()
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(t.caption(detail).mt_1())
            .child(self.dots(&dialog.entry, t).mt_6())
            .child(self.notice(&dialog.entry, wait, t))
            .child(
                text_button(t, "cancel-pin", "Cancel")
                    .mt_0()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.guard.close_dialog();
                        cx.notify();
                    })),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .id("pin-backdrop")
                        .occlude()
                        .bg(rgba(0x00000080))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.guard.close_dialog();
                            cx.notify();
                        })),
                )
                .child(panel),
        )
    }

    pub(super) fn security(&self, t: Theme, cx: &mut Context<Self>) -> Div {
        let guard = &self.guard;
        let on = guard.lock.enabled();
        let touch = guard.lock.touch_id();
        let line = || {
            div()
                .ml(px(70.))
                .mr_3()
                .h(px(1.))
                .bg(rgb(t.ink).alpha(0.075))
        };
        card(t)
            .mt_4()
            .pt_5()
            .px_3()
            .pb_3()
            .child(section("Security"))
            .child(
                self.security_row(
                    "Lock",
                    "App lock",
                    "Locks when Momoni opens and after 5 minutes without use",
                    t,
                )
                .child(
                    switch(t, "app-lock", "App lock", on, guard.pin_switch.value()).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if !this.guard.lock.busy() {
                                this.open_pin(if this.guard.lock.enabled() {
                                    Step::Current { remove: true }
                                } else {
                                    Step::New
                                });
                                cx.notify();
                            }
                        }),
                    ),
                ),
            )
            .when(on && (guard.biometrics || touch), |d| {
                d.child(line()).child(
                    self.security_row(
                        "Fingerprint",
                        "Touch ID",
                        if guard.biometrics {
                            "Unlock with your fingerprint instead of the PIN"
                        } else {
                            "Not available right now. Use your PIN"
                        },
                        t,
                    )
                    .child(
                        switch(t, "touch-id", "Touch ID", touch, guard.touch_switch.value())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_touch_id(!this.guard.lock.touch_id(), cx);
                            })),
                    ),
                )
            })
            .when(on, |d| {
                d.child(line()).child(
                    self.security_row("Pin", "PIN", "6 digits", t).child(
                        row()
                            .gap_2()
                            .child(
                                t.button(false)
                                    .id("change-pin")
                                    .role(Role::Button)
                                    .focusable()
                                    .tab_stop(true)
                                    .focus_visible(|r| r.underline())
                                    .child("Change")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_pin(Step::Current { remove: false });
                                        cx.notify();
                                    })),
                            )
                            .child(
                                t.button(false)
                                    .id("lock-now")
                                    .role(Role::Button)
                                    .focusable()
                                    .tab_stop(true)
                                    .focus_visible(|r| r.underline())
                                    .child("Lock now  ⌘L")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.lock_now();
                                        cx.notify();
                                    })),
                            ),
                    ),
                )
            })
            .when_some(guard.error, |d, error| {
                d.child(t.caption(error).px_3().pb_3())
            })
    }

    fn security_row(
        &self,
        icon: &'static str,
        name: &'static str,
        detail: &'static str,
        t: Theme,
    ) -> Div {
        row()
            .min_h(px(76.))
            .p_3()
            .gap_4()
            .child(
                row()
                    .size(px(42.))
                    .flex_shrink_0()
                    .justify_center()
                    .rounded(px(12.))
                    .bg(rgb(t.ink).alpha(0.07))
                    .child(self.icons.marks.symbol(icon, 23.)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(t.caption(detail).mt_1().text_size(px(13.))),
            )
    }
}

fn text_button(t: Theme, id: &'static str, label: &'static str) -> Stateful<Div> {
    t.caption(label)
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .mt_3()
        .px_4()
        .py_2()
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|s| s.text_color(rgb(t.ink)))
        .active(|s| s.opacity(0.7))
}

/// `position` runs from zero (off) to one (on).
fn switch(
    t: Theme,
    id: &'static str,
    label: &'static str,
    on: bool,
    position: f32,
) -> Stateful<Div> {
    let green = if t.light() { 0x16814c } else { 0x35a56d };
    div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .focusable()
        .tab_stop(true)
        .relative()
        .flex_shrink_0()
        .w(px(44.))
        .h(px(26.))
        .rounded_full()
        .border_1()
        .border_color(rgba(0))
        .focus_visible(|r| r.border_color(rgb(t.ink)))
        .cursor_pointer()
        .bg(rgb(t.ink).alpha(0.17 * (1. - position)))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_full()
                .bg(rgb(green).alpha(position)),
        )
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(2. + 18. * position))
                .size(px(20.))
                .rounded_full()
                .bg(rgb(0xffffff))
                .shadow_sm(),
        )
        .active(|r| r.opacity(0.8))
}

#[cfg(test)]
mod tests {
    use super::{
        Dashboard, Duration, IDLE, Instant, Keystroke, Moment, SystemTime, digit, wait_text,
    };

    fn key(name: &str, typed: Option<&str>) -> Keystroke {
        Keystroke {
            key: name.into(),
            key_char: typed.map(Into::into),
            ..Default::default()
        }
    }

    #[test]
    fn reads_digits_from_any_layout_but_not_shortcuts() {
        assert_eq!(digit(&key("4", Some("4"))), Some('4'));
        // French keyboards type digits with Shift.
        assert_eq!(digit(&key("&", Some("1"))), Some('1'));
        assert_eq!(digit(&key("a", Some("a"))), None);
        assert_eq!(digit(&key("f1", None)), None);
        let mut shortcut = key("1", Some("1"));
        shortcut.modifiers.platform = true;
        assert_eq!(digit(&shortcut), None);
    }

    #[test]
    fn sleep_and_clock_changes_count_as_time_away() {
        let start = Moment::now();
        let minute = Duration::from_secs(60);
        // Asleep: only the clock moves.
        let woke = Moment(start.0, start.1 + minute * 10);
        assert!(start.idle(woke) >= IDLE);
        // The clock was set back while the app kept running.
        let changed = Moment(start.0 + minute * 6, start.1 - minute * 60);
        assert!(start.idle(changed) >= IDLE);
        assert!(start.idle(Moment(start.0 + minute, start.1 + minute)) < IDLE);
    }

    #[test]
    fn an_app_without_a_pin_never_locks() {
        let mut dashboard = Dashboard::default();
        dashboard
            .guard
            .used
            .set(Moment(Instant::now(), SystemTime::UNIX_EPOCH));
        assert!(!dashboard.lock_when_idle() && !dashboard.guard.locked());
    }

    #[test]
    fn wait_is_readable() {
        assert!(wait_text(30).ends_with("in 30 s."));
        assert!(wait_text(605).ends_with("in 10:05."));
    }
}
