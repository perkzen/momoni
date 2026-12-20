mod banking;
mod model;
mod ui;
use gpui::{prelude::*, *};
use std::path::PathBuf;

#[derive(Default)]
struct Dashboard {
    icons: ui::ProviderIcons,
    connections: [Connection; BANKS.len()],
    overview: bool,
    selection: Option<(usize, std::time::Instant)>,
    returning: Option<std::time::Instant>,
    transition: Option<std::time::Instant>,
    highlight: ui::Motion,
    sidebar_width: ui::Motion,
    hover: [ui::Motion; BANKS.len()],
    reduced: bool,
}
const BANKS: [&str; 3] = ["Revolut", "OTP banka", "Trade Republic"];

#[derive(Default)]
struct Connection {
    pending: Option<banking::Pending>,
    account: Option<banking::Account>,
    balance: Option<banking::Balance>,
    busy: bool,
    message: Option<&'static str>,
}

enum Step {
    Open(banking::Pending, String),
    Read(banking::Account, Result<banking::Balance, &'static str>),
    Cancel,
}
impl Dashboard {
    fn connect(&mut self, index: usize, cx: &mut Context<Self>) {
        let link = &mut self.connections[index];
        if link.busy {
            return;
        }
        link.message = None;
        let job = if let Some(pending) = link.pending.as_ref() {
            let raw = cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default();
            let code = match pending.code(&raw) {
                Ok(code) => code,
                Err(message) => {
                    link.message = Some(message);
                    cx.notify();
                    return;
                }
            };
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
            let pending = link.pending.take().unwrap();
            cx.background_spawn(async move {
                let account = pending.exchange(code)?;
                let result = account.read();
                Ok(Step::Read(account, result))
            })
        } else if let Some(account) = link.account.take() {
            cx.background_spawn(async move {
                let result = account.read();
                Ok(Step::Read(account, result))
            })
        } else {
            let existing = configured_key();
            let picker = existing.is_none().then(|| {
                cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some("Choose Enable Banking PEM".into()),
                })
            });
            cx.background_spawn(async move {
                let path = if let Some(picker) = picker {
                    picker
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .flatten()
                        .and_then(|mut paths| paths.pop())
                } else {
                    existing
                };
                let Some(path) = path else {
                    return Ok(Step::Cancel);
                };
                let (pending, url) = banking::start(&path, BANKS[index])?;
                Ok(Step::Open(pending, url))
            })
        };
        link.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result: Result<Step, &'static str> = job.await;
            this.update(cx, |this, cx| {
                let link = &mut this.connections[index];
                link.busy = false;
                match result {
                    Ok(Step::Open(pending, url)) => {
                        link.pending = Some(pending);
                        cx.open_url(&url);
                    }
                    Ok(Step::Read(account, result)) => {
                        link.account = Some(account);
                        match result {
                            Ok(balance) => {
                                link.balance = Some(balance);
                                this.navigate(true);
                            }
                            Err(message) => link.message = Some(message),
                        }
                    }
                    Ok(Step::Cancel) => (),
                    Err(message) => link.message = Some(message),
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

actions!(momoni, [Quit, ToggleSidebar]);
fn main() {
    gpui_platform::application().run(|cx| {
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-b", ToggleSidebar, None),
        ]);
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
            |_, cx| {
                let dashboard = cx.new(|_| Dashboard {
                    reduced: std::process::Command::new("/usr/bin/defaults")
                        .args(["read", "com.apple.universalaccess", "reduceMotion"])
                        .output()
                        .is_ok_and(|out| out.stdout.starts_with(b"1")),
                    ..Default::default()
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
