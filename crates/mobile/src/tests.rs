use super::*;
use momoni_services::lock::Vault;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Memory(Mutex<Option<Vec<u8>>>);
impl Vault for Memory {
    fn load(&self) -> std::result::Result<Option<Vec<u8>>, &'static str> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn save(&self, data: &[u8]) -> std::result::Result<(), &'static str> {
        *self.0.lock().unwrap() = Some(data.to_vec());
        Ok(())
    }
    fn remove(&self) -> std::result::Result<(), &'static str> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

const NO_KEYS: Keys = Keys {
    current: || None,
    save: |_, _| Ok(()),
    remove: || {},
};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("momoni-phone-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
    fn app(&self, vault: Arc<Memory>) -> App {
        let (lock, job) = AppLock::with_vault(vault);
        App::open(&self.0, lock, Some(job), NO_KEYS, 1000)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// What `Finance` and the lock are made of can live in the app's module, which
/// must be able to move between threads.
#[test]
fn the_app_can_move_between_threads() {
    fn moves<T: Send>() {}
    moves::<App>();
}

#[test]
fn a_new_app_says_to_connect_a_bank() {
    let folder = Folder::new("new");
    let mut app = folder.app(Arc::default());
    let status = app.status(1001, today());
    assert!(!status.locked && !status.busy && !status.linked && !status.can_refresh);
    let page = app.overview("1M", 340.);
    assert_eq!(page.blank.button, "Connect a bank");
    assert!(!page.net_shown && page.accounts.is_empty());
    assert_eq!(app.connect(0).message, "Add your Enable Banking key first.");
    assert!(!app.finish_connect(0, "https://example.com").ok);
    assert!(!app.connect(99).ok);
}

#[test]
fn a_pin_locks_the_app_after_it_was_away() {
    let folder = Folder::new("lock");
    let vault = Arc::<Memory>::default();
    let mut app = folder.app(vault.clone());
    assert!(!app.set_pin("", "12", 1000).ok);
    assert!(app.set_pin("", "1234", 1000).ok);
    let status = app.status(1000 + IDLE - 1, today());
    assert!(!status.locked && status.locking);
    let status = app.status(status_time(IDLE), today());
    assert!(status.locked);
    assert!(app.overview("1M", 340.).blank.title.is_empty());
    assert!(!app.set_appearance("dark").ok);
    assert_eq!(app.unlock("0000", 2000).message, "Wrong PIN.");
    assert!(app.unlock("1234", 2000).ok);
    // Changing it takes the old one.
    assert!(!app.check_pin("9999", 2000).ok && app.check_pin("1234", 2000).ok);
    assert!(!app.set_pin("9999", "5678", 2000).ok);
    assert!(app.set_pin("1234", "5678", 2000).ok);
    // A new start asks for it.
    let mut again = folder.app(vault);
    assert!(again.status(1001, today()).locked);
    assert!(again.unlock("5678", 3000).ok);
    assert!(again.remove_pin("5678", 3000).ok);
    assert!(!again.status(3001, today()).locking);
}

#[test]
fn the_owner_of_the_iphone_can_reset_a_forgotten_pin() {
    let folder = Folder::new("forgot");
    let vault = Arc::<Memory>::default();
    let mut app = folder.app(vault.clone());
    assert!(app.set_pin("", "1234", 1000).ok);
    // An open app has no lock to reset.
    assert!(!app.forgot_pin(0).ok);
    let mut app = folder.app(vault.clone());
    let epoch = app.status(1001, today()).epoch as u64;
    assert!(!app.forgot_pin(epoch + 1).ok);
    assert!(app.status(1002, today()).locked);
    assert!(app.forgot_pin(epoch).ok);
    let status = app.status(1003, today());
    assert!(!status.locked && !status.locking && status.error.is_empty());
    assert!(!folder.app(vault.clone()).status(1004, today()).locked);
    // A lock that cannot be read keeps the app shut, and resets the same way.
    vault.save(b"damaged").unwrap();
    let mut app = folder.app(vault.clone());
    let status = app.status(1005, today());
    assert!(status.locked && !status.lock_error.is_empty(), "{status:?}");
    assert!(app.forgot_pin(status.epoch as u64).ok);
    assert!(!app.status(1006, today()).locking);
    assert!(!folder.app(vault).status(1007, today()).locked);
}

/// A time this long after the check before it.
fn status_time(gap: i64) -> i64 {
    1000 + gap - 1 + gap
}

#[test]
fn made_up_accounts_fill_the_overview() {
    let folder = Folder::new("demo");
    let day = today();
    crate::demo::seed(&folder.0, day).unwrap();
    // A second start keeps what is there.
    crate::demo::seed(&folder.0, day).unwrap();
    let mut app = folder.app(Arc::default());
    let status = app.status(1001, day);
    assert!(status.linked && status.error.is_empty(), "{status:?}");
    let page = app.overview("1M", 340.);
    assert!(page.blank.title.is_empty());
    assert_eq!(page.assets.len(), 4, "{:?}", page.assets);
    assert!(page.net.whole.starts_with('€') && page.net_note.is_empty());
    assert!(page.chart.shown && page.chart.line.starts_with('M'));
    assert_eq!(page.chart.dates.len(), 4);
    let names: Vec<_> = page.accounts.iter().map(|a| a.name.as_str()).collect();
    assert!(
        names.contains(&"Revolut") && names.contains(&"OTP banka"),
        "{names:?}"
    );
    assert!(
        page.accounts.iter().all(|a| !a.icon.image.is_empty()),
        "{:?}",
        page.accounts
    );
    assert!(page.activity && !page.nothing_spent);
    assert_eq!(page.categories.len(), 5);
    assert_eq!(page.recent.len(), 6);
    assert!(!page.upcoming.is_empty());
    assert_eq!(page.investments.len(), 3);
    assert!(page.investments.iter().all(|l| !l.value.is_empty()));
    println!("{page:#?}");
}

#[test]
fn payments_are_listed_narrowed_and_categorized() {
    let folder = Folder::new("payments");
    let day = today();
    crate::demo::seed(&folder.0, day).unwrap();
    let mut app = folder.app(Arc::default());
    let all = app.transactions(&Query::default(), 20);
    assert!(all.blank.title.is_empty() && all.nothing.title.is_empty());
    let rows = |page: Transactions| -> Vec<Row> {
        let days = page.days.into_iter();
        days.flat_map(|day| {
            assert!(!day.name.is_empty() && !day.rows.is_empty());
            day.rows
        })
        .collect()
    };
    let days: std::collections::HashSet<_> = all.days.iter().map(|day| &day.key).collect();
    assert_eq!(days.len(), all.days.len(), "a day has one card");
    assert_eq!(rows(all.clone()).len(), 20);
    let every = rows(app.transactions(&Query::default(), usize::MAX));
    let keys: std::collections::HashSet<_> = every.iter().map(|r| &r.key).collect();
    assert_eq!(keys.len(), every.len(), "each row is told apart by its key");
    assert!(
        all.more > 0. && all.accounts.len() > 2,
        "{:?}",
        all.accounts
    );
    assert_eq!(
        all.categories.len(),
        momoni_core::insights::CATEGORIES.len() + 1
    );

    let groceries = Query {
        category: "Groceries",
        ..Query::default()
    };
    let page = app.transactions(&groceries, 1000);
    let rows = rows(page);
    assert!(!rows.is_empty() && rows.iter().all(|r| r.note.starts_with("Groceries")));

    let none = Query {
        search: "no such shop",
        ..Query::default()
    };
    let page = app.transactions(&none, 100);
    assert!(page.days.is_empty());
    assert_eq!(page.nothing.button, "Clear search");

    // An account that is gone does not hide everything.
    let gone = Query {
        account: "9/9",
        month: "1999-01-01",
        ..Query::default()
    };
    let page = app.transactions(&gone, 5);
    assert!(page.account.is_empty() && page.month.is_empty() && !page.days.is_empty());

    let row = &rows[0];
    let payment = app.payment(&row.key);
    assert_eq!(payment.category, "Groceries");
    assert!(payment.categories.iter().any(|c| c.key == "Dining"));
    assert!(app.categorize(&row.key, "Dining").ok);
    assert_eq!(app.payment(&row.key).category, "Dining");
    // Back to the automatic one.
    assert!(app.categorize(&row.key, "").ok);
    assert_eq!(app.payment(&row.key).category, "Groceries");
    assert!(!app.categorize(&row.key, "Nonsense").ok);
    assert!(app.payment("0/0/nothing").title.is_empty());
}

#[test]
fn settings_show_each_bank_and_what_can_be_done_with_it() {
    let folder = Folder::new("settings");
    let app = folder.app(Arc::default());
    let page = app.settings();
    let states: Vec<_> = page.banks.iter().map(|b| b.state.as_str()).collect();
    assert_eq!(states, ["new", "new", "import"]);
    assert!(!page.key && !page.binance && !page.prices && !page.pin);
    // What cannot be a key is not sent, so no answer will come.
    let mut app = app;
    assert!(!app.connect_binance("short", "shorter").ok);
    let page = app.settings();
    assert!(page.binance_answers == 0. && !page.binance_busy);

    crate::demo::seed(&folder.0, today()).unwrap();
    let mut app = folder.app(Arc::default());
    let page = app.settings();
    assert!(
        page.banks.iter().all(|b| b.state == "linked"),
        "{:?}",
        page.banks
    );
    let otp = &page.banks[1];
    assert_eq!(otp.accounts.len(), 2);
    assert!(app.toggle_hidden(1, 1).ok);
    assert!(!app.settings().banks[1].accounts[1].on);
    // Never `disconnect` or `choose` here: a real `Finance` writes the login
    // Keychain of whoever runs the tests, where the Mac app keeps its sessions.
}

#[test]
fn investments_add_up_and_ring_every_holding() {
    let folder = Folder::new("investments");
    let day = today();
    let app = folder.app(Arc::default());
    let none = app.investments();
    assert!(!none.blank.title.is_empty() && none.accounts.is_empty() && !none.total_shown);
    drop(app);
    crate::demo::seed(&folder.0, day).unwrap();
    let mut app = folder.app(Arc::default());
    let page = app.investments();
    let names: Vec<_> = page.accounts.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Trade Republic", "Binance", "OTP INR"]);
    let lines: Vec<_> = page.accounts.iter().flat_map(|a| &a.lines).collect();
    // Every line but the uninvested cash is a holding.
    assert_eq!(page.count, (lines.len() - 1).to_string());
    assert!(lines.iter().all(|l| !l.value.is_empty()));
    let arcs = [
        &page.ring_shares,
        &page.ring_coins,
        &page.ring_inr,
        &page.ring_cash,
    ];
    let drawn: usize = arcs.iter().map(|path| path.matches('M').count()).sum();
    assert_eq!(drawn, lines.len());
    assert!(
        page.accounts
            .iter()
            .all(|a| !a.value.whole.is_empty() && !a.bar.is_empty())
    );
    println!("{page:#?}");
    assert!(app.set_pin("", "1234", 1000).ok && app.lock_now().ok);
    assert!(app.investments().accounts.is_empty());
}

#[test]
fn spending_opens_step_by_step() {
    let folder = Folder::new("spending");
    let day = today();
    crate::demo::seed(&folder.0, day).unwrap();
    let mut app = folder.app(Arc::default());
    let look = Look::default();
    let page = app.spending(&look, 314., 30);
    assert!(
        page.blank.title.is_empty() && page.empty.title.is_empty(),
        "{page:#?}"
    );
    assert!(page.lead_shown && !page.lead.net.whole.is_empty() && !page.lead.rate.is_empty());
    assert_eq!(page.chart, "both");
    assert!(!page.flow.ribbons.is_empty() && !page.daily.days.is_empty());
    assert!(!page.categories.is_empty() && !page.merchants.is_empty() && !page.charges.is_empty());
    assert!(page.next.is_empty() && !page.previous.is_empty());
    assert!(page.rows.is_empty() && page.crumbs.is_empty());

    // Into the largest category, then one of its shops, and back.
    let category = Look {
        path: &page.categories[0].open,
        ..Look::default()
    };
    let inside = app.spending(&category, 314., 30);
    assert!(!inside.lead_shown && !inside.rows.is_empty(), "{inside:#?}");
    assert_eq!(inside.crumbs.len(), 2);
    assert_eq!(inside.back, "");
    if let Some(shop) = inside.flow.merchants.iter().find(|t| !t.open.is_empty()) {
        let deeper = app.spending(
            &Look {
                path: &shop.open,
                ..Look::default()
            },
            314.,
            30,
        );
        assert_eq!(deeper.crumbs.len(), 3);
        assert_eq!(deeper.back, inside.path);
    }
    let day_look = inside.daily.days.iter().find(|d| !d.open.is_empty());
    if let Some(found) = day_look {
        let one = app.spending(
            &Look {
                path: &found.open,
                ..Look::default()
            },
            314.,
            30,
        );
        assert!(!one.rows.is_empty());
    }
    // From Overview, by the name of a category.
    let named = format!("c:{}", page.categories[0].key);
    let same = app.spending(
        &Look {
            path: &named,
            ..Look::default()
        },
        314.,
        30,
    );
    assert_eq!(same.path, inside.path);

    // A month without that part steps back out, one account narrows the list.
    let gone = Look {
        path: "c:Taxes",
        ..Look::default()
    };
    assert!(app.spending(&gone, 314., 30).lead_shown);
    let earlier = app.spending(
        &Look {
            month: &page.previous,
            ..Look::default()
        },
        314.,
        30,
    );
    assert_eq!(earlier.month, page.previous);
    assert_eq!(earlier.next, page.month);
    let account = Look {
        account: &page.accounts[1].value,
        ..Look::default()
    };
    assert_eq!(
        app.spending(&account, 314., 30).account,
        page.accounts[1].value
    );
    println!("{page:#?}");
    assert!(app.set_pin("", "1234", 1000).ok && app.lock_now().ok);
    assert!(app.spending(&look, 314., 30).categories.is_empty());
}

/// The narrowest and the widest iPhone, less the room a screen and a card keep.
#[test]
fn the_charts_stay_inside_the_card_on_any_iphone() {
    let folder = Folder::new("widths");
    let day = today();
    crate::demo::seed(&folder.0, day).unwrap();
    let app = folder.app(Arc::default());
    for width in [375. - 76., 440. - 76.] {
        let flow = app.spending(&Look::default(), width, 30).flow;
        assert!(flow.shown && !flow.ribbons.is_empty() && !flow.merchants.is_empty());
        assert!(flow.label_left < flow.merchant_left && flow.merchant_left < width - 60.);
        assert!(flow.rails.iter().all(|r| r.x >= 0. && r.x + 4. <= width));
        let tags = flow.categories.iter().chain(&flow.merchants);
        for tag in tags {
            assert!(tag.top >= 0. && tag.height > 0., "{tag:?}");
            assert!(tag.top + tag.height <= flow.height + 1., "{tag:?}");
        }
        assert!(flow.ribbons.iter().all(|r| !r.path.contains('-')));
    }
}

#[test]
fn a_pattern_is_drawn_once_and_the_last_one_stays_meanwhile() {
    let folder = Folder::new("patterns");
    let mut app = folder.app(Arc::default());
    let status = app.status(1000, today());
    assert!(status.pattern == "Plain" && status.glass);
    assert_eq!(app.backdrop(false, 40., 90.), "");
    assert!(!app.set_pattern("Tartan").ok);
    assert!(app.set_pattern("Rings").ok && app.set_glass(false).ok);
    let status = app.status(1000, today());
    assert!(status.pattern == "Rings" && !status.glass);

    let wait = |app: &mut App, light: bool, last: &str| {
        for _ in 0..500 {
            let file = app.backdrop(light, 40., 90.);
            if !file.is_empty() && file != last {
                return file;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            app.status(1000, today());
        }
        panic!("nothing was drawn");
    };
    let rings = wait(&mut app, false, "");
    let file = |name: &str| folder.0.join("pictures").join(name);
    assert!(std::fs::read(file(&rings)).unwrap().starts_with(b"\x89PNG"));
    // A light page does not show a dark picture, not even for a moment.
    assert_eq!(app.backdrop(true, 40., 90.), "");
    assert_ne!(wait(&mut app, true, ""), rings);

    assert_eq!(app.backdrop(false, 40., 90.), rings);
    assert!(app.set_pattern("Dots").ok);
    assert_eq!(app.backdrop(false, 40., 90.), rings);
    assert_ne!(wait(&mut app, false, &rings), rings);
    assert!(!file(&rings).exists(), "old pictures do not pile up");

    assert!(app.set_pattern("Plain").ok);
    assert_eq!(app.backdrop(false, 40., 90.), "");
}

#[test]
fn every_pattern_has_a_small_picture() {
    let folder = Folder::new("swatches");
    let mut app = folder.app(Arc::default());
    let mut swatches = vec![];
    for _ in 0..500 {
        app.status(1000, today());
        swatches = app.patterns(true, 40., 50.);
        if swatches.iter().skip(1).all(|s| !s.image.is_empty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(swatches.len(), 8);
    assert!(swatches[0].name == "Plain" && swatches[0].image.is_empty());
    let read = |s: &Swatch| std::fs::read(folder.0.join("pictures").join(&s.image)).unwrap();
    let pictures: std::collections::HashSet<_> = swatches[1..].iter().map(read).collect();
    assert_eq!(pictures.len(), 7, "each one is different");
}
