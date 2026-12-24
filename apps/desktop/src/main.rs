mod callback;
mod form;
mod touch_id;
use momoni_services::{BANKS, Effect, Finance, Pattern};
mod ui;
use gpui::{prelude::*, *};
use std::path::PathBuf;

#[derive(Default)]
struct Dashboard {
    icons: ui::ProviderIcons,
    root_focus: Option<FocusHandle>,
    finance: Finance,
    guard: ui::Guard,
    assistants: ui::Assistants,
    appearance_error: Option<&'static str>,
    overlay: ui::Layer<ui::BankOverlay>,
    notice: Option<ui::Notice>,
    startup_error: Option<&'static str>,
    /// Why the last change to the investments was refused.
    investing: Option<&'static str>,
    page: ui::Page,
    filters: ui::Filters,
    overview: ui::Overview,
    calendar: ui::Picker,
    refresh: ui::Refresh,
    allocation: ui::Allocation,
    setup: ui::Setup,
    arrival: ui::Arrival,
    /// The picture on a page that has nothing yet.
    scene: ui::Motion,
    highlight: ui::Motion,
    sidebar_width: ui::Motion,
    nav_hover: [ui::Motion; ui::Page::ALL.len()],
    hover: [ui::Motion; BANKS.len()],
    binance_hover: ui::Motion,
    price_switch: ui::Motion,
    patterns: ui::Patterns,
    /// The glass setting, which only shows with a pattern.
    glass_row: ui::Motion,
    glass_switch: ui::Motion,
    reduced: bool,
    /// The last press was a key, not the mouse.
    keys: bool,
}
impl Dashboard {
    fn check_connections(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1800))
                    .await;
                let Ok(jobs) = this.update(cx, |this, cx| {
                    this.check_prices(cx);
                    this.refresh_binance(cx);
                    let jobs = this.finance.scheduled_banks();
                    if !jobs.is_empty() {
                        cx.notify()
                    }
                    jobs
                }) else {
                    break;
                };
                for job in jobs {
                    let result = cx
                        .background_executor()
                        .spawn(async move { job.run(None) })
                        .await;
                    if this
                        .update(cx, |this, cx| {
                            this.finance.finish(result);
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }
        })
        .detach();
        self.check_prices(cx);
        self.refresh_binance(cx);
        for job in self.finance.startup_checks() {
            let work = cx.background_spawn(async move { job.run(None) });
            cx.spawn(async move |this, cx| {
                let result = work.await;
                let _ = this.update(cx, |this, cx| {
                    // Background checks must not navigate away from the current screen.
                    this.finance.finish(result);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn connect(&mut self, index: usize, cx: &mut Context<Self>) {
        let callback = self.finance.connections()[index].pending().then(|| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default()
        });
        let Some(job) = self.finance.prepare(index, callback.as_deref()) else {
            cx.notify();
            return;
        };
        if callback.is_some() {
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        }
        self.run_job(index, job, cx);
    }

    fn run_job(&mut self, index: usize, job: momoni_services::Job, cx: &mut Context<Self>) {
        self.setup = ui::Setup::connecting(index);
        let existing = job.needs_key().then(configured_key).flatten();
        let picker = (job.needs_key() && existing.is_none()).then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: BANKS[index]
                    .provider
                    .map(|provider| format!("Choose {} PEM", provider.name).into()),
            })
        });
        cx.notify();
        let work = cx.background_spawn(async move {
            let key = if let Some(picker) = picker {
                picker
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten()
                    .and_then(|mut paths| paths.pop())
            } else {
                existing
            };
            job.run(key)
        });
        cx.spawn(async move |this, cx| {
            let completion = work.await;
            this.update(cx, |this, cx| {
                match this.finance.finish(completion) {
                    Effect::OpenBrowser(url) => {
                        match this.listen(index, cx) {
                            Ok(()) => cx.open_url(&url),
                            Err(e) if e.kind()==std::io::ErrorKind::NotFound => cx.open_url(&url),
                            Err(_) => this.finance.stop_pending(index,"Could not start the secure local return. Check port 28787 and the local certificate."),
                        }
                    }
                    Effect::BalanceUpdated => this.go(ui::Page::Overview),
                    Effect::None => (),
                }
                let link = &this.finance.connections()[index];
                if !link.pending() && link.choices().is_empty() {
                    this.setup = ui::Setup::Open(ui::Section::Integrations);
                }
                cx.notify()
            })
            .ok();
        })
        .detach();
    }
}

fn configured_key() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("HOME")?).join(".config/momoni");
    let mut keys = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|s| s == "pem") && p.is_file());
    let first = keys.next()?;
    keys.next().is_none().then_some(first)
}

actions!(
    momoni,
    [
        Quit,
        ToggleSidebar,
        LockNow,
        RefreshAll,
        Find,
        DismissOverlay,
        FocusNext,
        FocusPrevious
    ]
);
fn main() {
    gpui_platform::application().run(|cx| {
        cx.bind_keys([
            KeyBinding::new("escape", DismissOverlay, None),
            KeyBinding::new("tab", FocusNext, None),
            KeyBinding::new("shift-tab", FocusPrevious, None),
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-b", ToggleSidebar, None),
            KeyBinding::new("cmd-l", LockNow, None),
            KeyBinding::new("cmd-r", RefreshAll, None),
            KeyBinding::new("cmd-f", Find, None),
        ]);
        ui::bind_field_keys(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(1100.), px(680.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(840.), px(540.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Momoni".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                let dashboard = cx.new(|cx| {
                    cx.observe_window_activation(window, |this: &mut Dashboard, window, cx| {
                        if window.is_window_active() {
                            // The timer can be late after sleep.
                            if this.lock_when_idle() {
                                cx.notify();
                            }
                            if this.finance.sync_shared() {
                                // There can be new shares.
                                this.check_prices(cx);
                                cx.notify();
                            }
                            this.offer_touch_id(cx);
                        } else if this.filters.close_menu() {
                            cx.notify();
                        }
                    })
                    .detach();
                    cx.observe_keystrokes(|this: &mut Dashboard, _, _, _| this.note_key())
                        .detach();
                    let (guard, lock_job) = ui::Guard::saved();
                    let result = std::env::var_os("HOME")
                        .ok_or("Home directory unavailable.")
                        .and_then(|home| {
                            Finance::open(
                                &PathBuf::from(home).join("Library/Application Support/Momoni"),
                            )
                        });
                    let startup_error = result.as_ref().err().copied();
                    let finance = result.unwrap_or_default();
                    ui::apply_appearance(finance.appearance(), cx);
                    let restored = finance.connections().iter().any(|link| link.linked());
                    let reduced = std::process::Command::new("/usr/bin/defaults")
                        .args(["read", "com.apple.universalaccess", "reduceMotion"])
                        .output()
                        .is_ok_and(|out| out.stdout.starts_with(b"1"));
                    cx.set_reduce_motion(reduced);
                    let mut dashboard = Dashboard {
                        assistants: ui::Assistants::new(finance.assistants()),
                        price_switch: ui::Motion::resting(finance.investments().prices),
                        glass_row: ui::Motion::resting(finance.pattern() != Pattern::Plain),
                        glass_switch: ui::Motion::resting(finance.glass()),
                        finance,
                        guard,
                        startup_error,
                        reduced,
                        ..Default::default()
                    };
                    dashboard.start_page(restored);
                    dashboard.start_guard(lock_job, cx);
                    dashboard
                });
                dashboard.update(cx, |this, cx| this.check_connections(cx));
                cx.background_spawn(async { momoni_services::import::forget_old_sign_ins() })
                    .detach();
                let weak = dashboard.downgrade();
                cx.on_action(move |_: &DismissOverlay, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.escape();
                        cx.notify();
                    });
                });
                let weak = dashboard.downgrade();
                cx.on_action(move |_: &LockNow, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.lock_now();
                        cx.notify();
                    });
                });
                let weak = dashboard.downgrade();
                cx.on_action(move |_: &RefreshAll, cx| {
                    let _ = weak.update(cx, |this, cx| this.refresh_all(cx));
                });
                let weak = dashboard.downgrade();
                cx.on_action(move |_: &ToggleSidebar, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.toggle_sidebar(true);
                        cx.notify();
                    });
                });
                dashboard
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
