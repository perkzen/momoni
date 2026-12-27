use super::*;
use momoni_services::{
    lock::Vault,
    transfer::{Offer, Progress},
};
use momoni_storage::keychain::Item;
use std::{
    collections::HashMap,
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    time::Duration,
};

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

/// The other secrets, for one test.
#[derive(Default)]
struct Safe(Mutex<HashMap<Item, Vec<u8>>>);
impl transfer::Vault for Safe {
    fn read(&self, item: &Item) -> std::result::Result<Option<Vec<u8>>, &'static str> {
        Ok(self.0.lock().unwrap().get(item).cloned())
    }
    fn write(&self, item: &Item, data: Option<&[u8]>) -> std::result::Result<(), &'static str> {
        let mut items = self.0.lock().unwrap();
        match data {
            Some(data) => items.insert(item.clone(), data.into()),
            None => items.remove(item),
        };
        Ok(())
    }
    fn forget_keys(&self) -> std::result::Result<(), &'static str> {
        let mut items = self.0.lock().unwrap();
        items.retain(|item, _| !matches!(item, Item::Key(_) | Item::CurrentKey));
        Ok(())
    }
}

struct Nothing;
impl transfer::Vault for Nothing {
    fn read(&self, _: &Item) -> std::result::Result<Option<Vec<u8>>, &'static str> {
        Ok(None)
    }
    fn write(&self, _: &Item, _: Option<&[u8]>) -> std::result::Result<(), &'static str> {
        Ok(())
    }
    fn forget_keys(&self) -> std::result::Result<(), &'static str> {
        Ok(())
    }
}

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("momoni-phone-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
    fn app(&self, vault: Arc<Memory>) -> App {
        let (lock, job) = AppLock::with_vault(vault);
        App::open(&self.0, lock, Some(job), &Nothing, 1000)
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
fn a_new_app_says_to_copy_from_the_mac() {
    let folder = Folder::new("new");
    let mut app = folder.app(Arc::default());
    let status = app.status(1001, today());
    assert!(!status.locked && !status.busy && !status.linked && !status.can_refresh);
    let page = app.overview("1M", 340.);
    assert_eq!(page.blank.button, "Copy from your Mac");
    // Each page has a picture of its own.
    assert_eq!(page.blank.scene, "accounts");
    let list = app.transactions(&Query::default(), 20);
    assert_eq!(list.blank.scene, "payments");
    let month = app.spending(&Look::default(), 314., 30);
    assert_eq!(month.blank.scene, "spending");
    assert_eq!(app.investments().blank.scene, "investments");
    assert!(!page.net_shown && page.accounts.is_empty());
    let page = app.settings();
    assert!(!page.filled && page.copied.is_empty() && page.troubles.is_empty() && !page.pin);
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
    assert!(app.overview("1M", 340.).blank.title.is_empty() && !app.settings().open);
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

    let pictured = |choices: &[Choice]| {
        let icons = choices.iter().map(|c| &c.icon);
        icons.for_each(|i| assert!(!i.image.is_empty() || !i.drawing.is_empty(), "{choices:?}"));
    };
    pictured(&all.accounts);
    pictured(&all.categories);
    let logos = all
        .accounts
        .iter()
        .skip(1)
        .all(|a| !a.icon.image.is_empty());
    assert!(logos, "each account has its bank's logo");

    // Two days can be picked in either order.
    let week = |from: &str, to: &str| {
        let month = "range";
        let page = app.transactions(
            &Query {
                month,
                from,
                to,
                ..Query::default()
            },
            usize::MAX,
        );
        (page.range.clone(), rows(page).len())
    };
    let (last, first) = (day.to_string(), (day - chrono::Days::new(6)).to_string());
    let (name, count) = week(&first, &last);
    assert!(!name.is_empty() && count > 0 && count < every.len());
    assert_eq!(week(&last, &first), (name, count));
    // With one of them nothing is left out yet.
    assert_eq!(week(&first, ""), (String::new(), every.len()));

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
    assert_eq!(page.nothing.scene, "search");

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
fn settings_say_what_a_bank_needs_from_the_mac() {
    let folder = Folder::new("settings");
    crate::demo::seed(&folder.0, today()).unwrap();
    let page = folder.app(Arc::default()).settings();
    assert!(page.open && page.filled && !page.pin && !page.face);
    // Not from a Mac, so there is no time of a copy to tell.
    assert_eq!(page.copied, "");
    assert!(page.troubles.is_empty(), "{:?}", page.troubles);

    // A bank without the right to read its payments.
    let folder = Folder::new("settings-2");
    let mut store = momoni_storage::Store::open(&folder.0).unwrap();
    store
        .select("revolut", &["Current · EUR · •••• 1111".into()])
        .unwrap();
    drop(store);
    let page = folder.app(Arc::default()).settings();
    let said: Vec<_> = page
        .troubles
        .iter()
        .map(|line| (line.name.as_str(), line.below.as_str()))
        .collect();
    let wanted = "Enable transactions on your Mac, then copy.";
    assert_eq!(said, [("Revolut", wanted)]);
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
    assert_eq!(app.backdrop(false, 40., 90.), Paper::default());
    assert!(!app.set_pattern("Tartan").ok);
    assert!(app.set_pattern("Rings").ok && app.set_glass(false).ok);
    let status = app.status(1000, today());
    assert!(status.pattern == "Rings" && !status.glass);

    let wait = |app: &mut App, light: bool, last: &str| {
        for _ in 0..500 {
            let paper = app.backdrop(light, 40., 90.);
            assert_eq!(paper.page.is_empty(), paper.glass.is_empty());
            let file = paper.page;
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
    let size = |name: &str| {
        let picture = std::fs::read(file(name)).unwrap();
        assert!(picture.starts_with(b"\x89PNG"));
        (picture[19], picture[23])
    };
    let soft = app.backdrop(false, 40., 90.).glass;
    assert_eq!((size(&rings), size(&soft)), ((120, 14), (40, 90)));
    // A light page does not show a dark picture, not even for a moment.
    assert_eq!(app.backdrop(true, 40., 90.), Paper::default());
    assert_ne!(wait(&mut app, true, ""), rings);

    assert_eq!(app.backdrop(false, 40., 90.).page, rings);
    assert!(app.set_pattern("Dots").ok);
    assert_eq!(app.backdrop(false, 40., 90.).page, rings);
    assert_ne!(wait(&mut app, false, &rings), rings);
    let gone = !file(&rings).exists() && !file(&soft).exists();
    assert!(gone, "old pictures do not pile up");

    assert!(app.set_pattern("Plain").ok);
    assert_eq!(app.backdrop(false, 40., 90.), Paper::default());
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

/// A Mac with made-up accounts, a made-up key and sessions that no bank knows.
fn made_up_mac(folder: &Folder, day: NaiveDate, open: Duration, hosts: &[Ipv4Addr]) -> Offer {
    demo::seed(&folder.0, day).unwrap();
    let made = std::process::Command::new("/usr/bin/openssl")
        .args(["genrsa", "2048"])
        .output()
        .unwrap();
    let key = folder.0.join("00000000-0000-4000-8000-000000000001.pem");
    std::fs::write(&key, made.stdout).unwrap();
    let safe = Safe::default();
    let store = momoni_storage::Store::open(&folder.0).unwrap();
    for bank in ["revolut", "otp"] {
        let accounts = store.selections(bank).unwrap().into_iter();
        let accounts: Vec<_> = accounts
            .map(|(label, _)| {
                let account = format!(
                    r#"{{"path":{key:?},"session_id":"{id}","valid_until":9999999999,"uid":"{id}","transactions":true}}"#,
                    id = "00000000-0000-4000-8000-0000000000aa"
                );
                (label, account.into_bytes())
            })
            .collect();
        let parts: Vec<_> = accounts
            .iter()
            .map(|(label, data)| format!("[{label:?},{data:?}]"))
            .collect();
        let saved = format!("[{}]", parts.join(","));
        safe.0
            .lock()
            .unwrap()
            .insert(Item::Session(bank), saved.into_bytes());
    }
    drop(store);
    let mut finance = Finance::open(&folder.0).unwrap();
    let copy = finance.copy_job().unwrap().run(&safe).unwrap();
    Offer::at(copy, hosts[0], hosts, open).unwrap()
}

fn copied(app: &mut App) -> Settings {
    let before = app.settings().copy_answers;
    for _ in 0..1500 {
        app.status(1001, today());
        if app.settings().copy_answers > before {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    app.settings()
}

#[test]
fn everything_comes_over_from_the_mac() {
    let (at_mac, at_phone) = (Folder::new("copy-mac"), Folder::new("copy-phone"));
    let offer = made_up_mac(
        &at_mac,
        today(),
        Duration::from_secs(60),
        &[Ipv4Addr::LOCALHOST],
    );
    let safe: &'static Safe = Box::leak(Box::default());
    let (lock, job) = AppLock::with_vault(Arc::<Memory>::default());
    let mut app = App::open(&at_phone.0, lock, Some(job), safe, 1000);
    app.offline = true;
    assert!(app.set_pin("", "1234", 1000).ok);

    // A wrong code changes nothing, and says why.
    assert!(app.copy_from_mac("hello").ok);
    assert!(app.settings().copying);
    assert!(!app.copy_from_mac(offer.code()).ok, "one at a time");
    let page = copied(&mut app);
    assert!(!page.copying && page.copy_error.contains("not a code"));
    assert!(!app.status(1001, today()).linked);

    assert!(app.copy_from_mac(offer.code()).ok);
    let page = copied(&mut app);
    assert_eq!(page.copy_error, "");
    assert!(page.filled && page.copied.starts_with("Copied today at "));
    assert_eq!(offer.progress(), Progress::Sent);
    let mac = at_mac.app(Arc::default());
    assert!(app.status(1001, today()).linked);
    assert!(app.overview("1M", 340.) == mac.overview("1M", 340.));
    assert!(app.investments() == mac.investments());
    // Its own lock stays.
    assert!(app.status(1001, today()).locking);
    let has = |item| safe.0.lock().unwrap().contains_key(&item);
    assert!(has(Item::CurrentKey) && has(Item::Session("otp")));

    // Another copy keeps the look that was chosen here, and so does removing it.
    assert!(
        app.set_appearance("light").ok && app.set_pattern("Waves").ok && app.set_glass(false).ok
    );
    let look = |app: &mut App| {
        let now = app.status(1001, today());
        (now.appearance, now.pattern, now.glass)
    };
    let chosen = look(&mut app);
    let offer = made_up_mac(
        &at_mac,
        today(),
        Duration::from_secs(60),
        &[Ipv4Addr::LOCALHOST],
    );
    assert!(app.copy_from_mac(offer.code()).ok);
    assert_eq!(copied(&mut app).copy_error, "");
    assert_eq!(look(&mut app), chosen);

    // And all of it goes away again, except the lock.
    assert!(app.lock_now().ok && !app.erase().ok && app.unlock("1234", 1001).ok);
    assert!(app.erase().ok);
    assert!(safe.0.lock().unwrap().is_empty());
    let page = app.settings();
    assert!(!page.filled && page.copied.is_empty() && page.pin);
    assert_eq!(look(&mut app), chosen);
    assert!(!app.status(1001, today()).linked);
    assert_eq!(app.overview("1M", 340.).blank.button, "Copy from your Mac");
}

#[test]
fn a_copy_can_be_cancelled_and_a_locked_app_does_not_start_one() {
    let folder = Folder::new("copy-cancel");
    let mut app = folder.app(Arc::default());
    // Nobody answers at this address, which is only for documents.
    let code = format!("MOMONI1:{}:9:192.0.2.1", "0".repeat(64));
    assert!(app.copy_from_mac(&code).ok && app.settings().copying);
    assert!(app.cancel_copy().ok && !app.settings().copying);
    assert_eq!(app.settings().copy_answers, 0.);
    assert!(app.set_pin("", "1234", 1000).ok && app.lock_now().ok);
    assert!(!app.copy_from_mac(&code).ok);
}

/// For a trial in the simulator, which shares the network of the Mac.
#[test]
#[ignore = "waits ten minutes for the simulator and prints the code to paste"]
fn a_made_up_mac_for_the_simulator() {
    let folder = Folder::new("copy-trial");
    let day = today() - chrono::Days::new(1);
    let offer = made_up_mac(
        &folder,
        day,
        Duration::from_secs(600),
        &[Ipv4Addr::LOCALHOST],
    );
    println!("{}", offer.code());
    while offer.progress() == Progress::Waiting {
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("{:?}", offer.progress());
}
