# Momoni architecture

The Cargo workspace has two executables and five libraries. Only the desktop app depends on GPUI. The iPhone app in `apps/ios` is built by Exact, outside the workspace.

| Package | Owns |
| --- | --- |
| `apps/desktop` | Window, clipboard, key picker, browser launch and background scheduling |
| `apps/mcp` | MCP server for AI agents. Reads the saved data, updates the OTP INR and imports Trade Republic exports |
| `apps/ios` | iPhone screens in Exact's Contract language, and the module that calls `crates/mobile` |
| `crates/mobile` | What each iPhone screen shows, as ready strings and chart paths, and the jobs the app runs |
| `crates/services` | Session state, authorization workflow, refresh, clearing and checked cash totals |
| `crates/integrations` | Bank registry, provider interfaces, Enable Banking, Lang & Schwarz and Binance HTTP requests and the Trade Republic export reader |
| `crates/storage` | SQLite schema, migrations and balance history |
| `crates/core` | EUR amounts in integer cents, exact coin amounts, parsing, formatting, balances, merchant aliases and spending summaries |

## Overview

`Finance::cash_history` starts from the current total and subtracts settled activity day by day, by booking date. It starts at the latest first-activity date among visible connected accounts, so every day covers all of them. An imported account has its whole history and counts as zero before it, so it does not shorten the chart. The same goes for a bank account whose balance equals the sum of its payments, when the first one is money in and older than the usual 90 days: it was opened then. It returns nothing for a missing balance, an account without settled activity, an account without synced activity or a balance recorded without its activity. The result is an estimate because a bank's available balance can include payments that are not booked yet.

`ui/screens/overview.rs` caches its report by activity revision and date, so hovering never classifies activity again. `ui/screens/overview/chart.rs` draws the line and maps the pointer to a day.

## Spending

`Finance::entries` applies account visibility, transfer detection and local category overrides. The desktop filters this list by account and date. `Summary::add` collects booked movements and pending payments in cents, but not pending money in, and `Summary::flow` groups expenses into categories and merchants. The smallest categories share a `bundled` branch, whose parts are categories. Each group retains its member names so clicking it can select the same expenses. The desktop handles layout, hit testing and rendering in `ui/insights/spending/sankey.rs`. Only the drawing step converts amounts to proportional widths.

Clicking narrows a `Selection`. `ui/insights/spending/scope.rs` keeps the path of selections, zooms between them and lists the matching payments. The report is cached by filters and selection, so animation frames do not classify activity again.

`insights/payee.rs` separates people and cash machines from businesses using statement text. `insights/recurring.rs` groups charges by account, name and category, then follows a price back through roughly monthly gaps. Known subscription services need two charges and may skip a month. Everything else needs three with a steadier price, or stays out of the list.

`Finance::entries` attaches a `Route` to own transfers when both banks are known. Evidence is a linked account's hashed IBAN, a provider name in the title or `Activity::counterparty_bank`. The Enable Banking adapter sets that field to a bank ID from the IBAN's bank code and never stores the IBAN itself. A transfer without evidence keeps a generic title.

## History

`Account::approved` is set by a new approval and lives only in memory. Until the full history arrives or an hour has passed, `read` sends `strategy=longest` without dates. Every other request covers 90 days. A limit or an ended consent is not followed by a second request.

`history::merge` joins an answer with the saved rows. The answer replaces them, except for older booked rows it left out. A row is the same payment when its reference and amount match, or its day and amount. Rows without a reference only have a number from their answer, so a kept one gets a new id when the number is taken. `history::span` notes a hole when a bank was not read for longer than an answer covers. `cash_history` and `complete_from` never go past it. Both are saved in one transaction with the rows.

## Investments

`investments.rs` in `crates/core` holds the arithmetic. Units and prices are whole millionths and money is whole cents. `portfolio` replays trades by date, purchases first, with an average cost that includes purchase fees. A holding uses the newer of its saved price and its last trade.

The INR is not in `BANKS`, because every connection counts as cash and would hide `cash_history`. `Finance` keeps it in `Investments`, saved in its own tables. AI agents can read and change it, see [MCP server](#mcp-server).

Shares from an export are in `Finance::shares`, not in `Investments`, because they belong to a bank and go when it is removed. `Finance::shared` leaves them empty. They use the same `portfolio` arithmetic without cash, and the same saved prices. Only valid ISINs are sent to the price service, since crypto has a short code instead.

`detect_inr` runs after each refresh and import. It copies matching payments, so that it stays when the bank is disconnected. It leaves out payments from more than 90 days before the last answer. They come with the full history of a new approval, and are already in the position the owner entered. It compares the hashed counterparty with `INR_ACCOUNT`. The key of a detected payment is its bank, day, amount and count, since bank references can change. A removed payment stays in the table with a flag, so a sync cannot add it again. A payment that was already added another way, with the same day and amount, is not added either.

`lang_schwarz::quotes` uses the addresses of the Lang & Schwarz website, which are not documented. It searches the number of an ISIN once, then reads the chart of that number and takes the last point. The answer must repeat the ISIN, or the price is dropped. Times in the chart are the clock in Berlin written as UTC. A batch stops at the first failure. `scheduled_prices` runs with the half-hour check and skips an ISIN that was asked in the last 25 minutes, also after a failure. The database keeps the day of a price. Its time and the numbers are only in memory. An ignored test, `the_real_service_answers`, checks the real service.

## Binance

`binance.rs` in `crates/integrations` can only read. `Read` lists every address it may call, and all of them are GET. Never add an address that changes anything, and never add another method. The Funding wallet is left out because its address needs POST.

`fetch` checks the permissions of the key first, every time. `only_reads` fails closed: reading must be on, and any other permission that is on refuses the key, including one Momoni does not know. `Finance` saves a new key only after that check.

`Amount` in `core::coins` holds 18 exact decimals, because the millionths used for shares cannot hold one satoshi. SQLite stores amounts and prices as text. `Coin::value` rounds once, to cents.

`merge` adds up spot, Earn and staking per coin. Spot coins that start with `LD` are receipts for flexible Earn and are skipped, unless the coin itself trades, such as LDO. A receipt without its Earn position counts as the coin behind it. Binance does not document these receipts. `Prices::eur` uses the EUR pair or goes through one other coin. It only takes pairs that trade now, since closed ones keep an old price.

A refresh replaces all coins in one transaction or changes nothing. The exception is an Earn product that Binance refuses for the account: the rest is saved and `left_out` names it. After a request limit, `retry_at` is saved and no job starts before it.

`binance/history.rs` reads how the coins were bought, one `Source` after another, after each refresh of the balances. `binance_history` saves where each source continues, so later checks are short. A failure ends the check without a message, since only the gain is missing. A source that Binance refuses is skipped. `coins::paid` replays the moves by time with an average cost, and gives a coin no cost when the moves explain less than 95% of it.

Like the INR, Binance is not in `BANKS`. `Finance::shared` loads the saved coins and their history for agents, never the key. `Finance::shared_investments`, which can write, does not load them. The request address holds the signature, so never show or log a request error.

`form.rs` in `apps/desktop` shows native dialogs. It adds an Edit menu while a dialog is open, because ⌘V needs one.

`ui/switch.rs` puts the system's own `NSSwitch` on a page. GPUI draws native views below the page and leaves a clear rectangle for each, so the switch brings the part of the card around it and fades by itself. The mouse goes to AppKit. Tab, Space and VoiceOver stay with GPUI. Its green comes from `setTrackColor:`, which Apple doesn't document. Without it a switch takes the accent color of the Mac. A switch shows what was asked for while a question about it is open, and goes back only when the answer is no. Otherwise it would slide back and forth.

## Add a bank

For a personal EUR cash account supported by Enable Banking, add its SVG to `crates/integrations/assets` and one entry to `BANKS` in `crates/integrations/src/lib.rs`. Use a unique stable ID, the provider's exact institution name, the country code, the SVG bytes and the shared provider. The picker, icons, overview and session slots follow registry order. The database uses the stable ID. Keep the ID unchanged if the display name changes.

For another browser-based provider using a local key, define a `Provider` and implement `Authorization` and `CashAccount`. Validate the callback against the pending request before exchanging the code. Return one choice per accessible EUR account. A single choice connects directly. With multiple choices, the user selects which balances to read. A provider with a different credential flow will need an extension to key selection.

## Import

A bank in `BANKS` without a provider is imported from a file. It has no session, so startup, scheduled checks and Refresh skip it. `trade_republic::read` parses the export and accepts only known columns. `import::read` runs it on a worker, and `Finance::import` merges the rows with the saved ones by transaction ID and type, then saves payments, trades and balance in one SQLite transaction.

`read` also returns a `ShareTrade` for each booking that changed the shares held. The type gives the direction, because the export has no sign that can be trusted. A type with an unknown direction is saved with zero units and `unclear`, and the page asks the owner to check it. A purchase or sale among the saved payments without its trade means that the file starts too late, so it is refused. So is the first file with trades when it starts after the oldest saved payment. Numbers about shares that cannot be read make a trade `unclear` and never stop the payments. Units are rounded to millionths, so a position with a sale and at most one millionth left per trade counts as sold.

The balance is the sum of all rows. Two checks protect it. In the first file, the running total may not be negative at the end of a day. A later file must share a payment with the saved ones. A refused file changes nothing.

`ui/import.rs` in `apps/desktop` holds the file picker, the drop target and the result message. The lock screen replaces the dashboard, so a locked window takes no files. Never put a real export in the repository.

## Session flow

1. The desktop asks `Finance::prepare` for a job. Each bank can have only one job in flight.
2. The desktop runs the job on a worker and sends its completion back to `Finance::finish`. The service returns an effect for the client to handle.
3. A successful read appends a balance observation to SQLite and updates the UI snapshot. Each selected account has its own persistent slot, assigned in provider order and reused for every refresh. A failed refresh retains the last known amount for that account. The total is unavailable if an account has never returned a balance. Clearing a bank removes its observations and session state.
4. The desktop opens SQLite in the user's Application Support directory and restores masked labels and the last known amounts offline. A background refresh runs once for each restored bank without opening an authorization flow or changing screens. Refresh reads selected account credentials from Keychain on a worker and verifies the saved order and expiry. The PEM stays in its original location. Session identifiers, private keys and authorization codes are never stored in SQLite.

Append numbered SQL migrations to `crates/storage/migrations` and register them in order in `MIGRATIONS`. Schema changes and the SQLite user version are committed together.

## App lock

`AppLock` in `crates/services/src/lock.rs` holds the state and hands out jobs, like `Finance`. One Keychain item stores a salted PBKDF2-HMAC-SHA256 hash, the Touch ID setting and the failed attempts. Each attempt is saved before the PIN is checked, so quitting does not give another free guess. A missing item means no lock. Any other read error, or a damaged item, keeps the app locked until the Mac's owner resets it.

`apps/desktop/src/touch_id.rs` asks macOS and only receives yes or no. Every lock has a number, so an older approval cannot open a newer lock. `ui/lock.rs` draws the lock screen instead of the dashboard, so nothing behind it is rendered. Bank jobs keep running. The lock covers the window only. The SQLite file stays unencrypted.

`ring` is optimized in debug builds because the hash would otherwise take over half a second.

## MCP server

`apps/mcp` builds `momoni-mcp`, which ships inside the app bundle. An agent starts it and talks over standard input and output using the official Rust SDK, which handles both the current protocol and older clients with an `initialize` handshake. Nothing else may be printed to standard output.

`Finance::shared` runs again for every question, so answers follow the app and the Settings switch. It uses `Store::snapshot`, which opens SQLite read-only, loads everything in one transaction and closes the file, so it never holds up a save. It refuses a missing file or another schema version, because only the app creates and migrates the database. Never use `Finance::open` there: it creates and migrates.

The INR tools write through `Finance::shared_investments`. It opens the existing file with the same checks and uses the same rules as the app. `match_investments` takes the totals OTP shows and saves the difference as trades and cash, so repeating it is safe.

`import_trade_republic` takes only a path. `import::shared` reads the file with the same reader, checks and transaction as a file dropped on the window. The reply has only counts, never a line of the file. What was imported can be read with `transactions`, `shares` and `share_trades`.

The app keeps investments and imported payments in memory, so it calls `sync_shared` before it saves any and when its window becomes active. That compares SQLite's `data_version`, which changes only when another connection saves. Without it, the app would bring removed entries back and drop payments that an agent imported.

`answers.rs` and `investments.rs` build each reply from the same reports as the app. Leave out hidden accounts, account hashes, and references from banks, exports and Binance. `net_worth` has the parts that Overview shows. `crypto` also lists coins without a price, which the app leaves out. Amounts are decimal strings, because a float could change a cent. Names are untrusted text.

Set `MOMONI_DATA_DIR` to run the server on test data. `rmcp` and `rmcp-macros` must have the same version in `Cargo.lock`.

## iPhone

The screens in `apps/ios` show what `crates/mobile` returns and send back what the owner does. They do no arithmetic on money. Amounts arrive formatted and charts arrive as paths. Logic that both apps need belongs in `crates/services`, so that they cannot drift apart.

`apps/ios/modules/momoni` is the bridge. Its `module.contract` declares the types and calls, and `rust/lib.rs` maps them to `crates/mobile`, so a new field goes in all three. The module has its own `Cargo.lock`. After a dependency change in the workspace, refresh it with `cargo metadata --manifest-path apps/ios/modules/momoni/rust/Cargo.toml --format-version 1 > /dev/null`.

Exact runs one call into the module at a time, so bank requests run on threads and the screens collect them with `status` about once a second.

The patterns behind the pages are drawings in `crates/services`, in `pattern.rs`, which both apps turn into pixels. A screen in Exact can only name a picture, so `crates/mobile` draws the chosen pattern once into a file in the app's cache folder, on a thread of its own, and the screens show it as `app:/cache/patterns/…`. iOS may empty that folder, and then the pattern is drawn again. Next to it lies the same picture blurred, for glass.

`apps/ios/modules/glass` is the glass that cards, menus and the bar are made of. It takes the steps of `glass` in the Mac app's `backdrop.rs`, so change both together. Each piece shows its part of the blurred picture and follows it as the page scrolls. The system's own glass is not used, because its shade depends on the size of a card.

`apps/ios/modules/switch` is a row with the system's own `UISwitch`. Exact's `input switch` is the same control, but Exact sets its color again after every tap, and on iOS 27 that cuts off the slide. As on the Mac, a switch shows what was asked for before it is saved: see `flip` in `settings.contract`.

The menus and the calendar in `menu.contract` are drawn by the app, because the system's menus cannot show bank logos. `app.contract` shows the open one above everything else, at the button that opened it, and never while the app is locked. `scenes.contract` has the Mac's pictures for empty pages. In `crates/mobile`, `empty.rs` draws a month without payments and `calendar.rs` lays out the calendar.

`apps/ios/modules/faceid` asks iOS to check the owner. An Exact `present` call must start from a tap, so the prompt that the lock screen opens by itself is `async`.

All data comes with a copy from the Mac, and the iPhone has no other way to connect a bank or Binance. With what it got it asks the banks, Binance and Lang & Schwarz itself. It keeps the bank key in the Keychain instead of a file. All its Keychain items are for that device only.

Pages that take each other's place stay laid out, one over the other. `Turned` in `parts.contract` slides the new one in, and the others are `inert`. `Fresh` fades in what changes as a whole, such as a month. Both take their timing from the Mac app. With Reduce Motion on, nothing slides, and the inherited `still` says so. After unlocking, the lock stays until the pages have something to show.

### Copy from the Mac

`crates/services/src/transfer.rs` builds and installs the copy. `Finance::copy_job` takes the database with SQLite's `serialize`, and its worker adds the keys and sessions from Keychain. The path to the `.pem` in a session is replaced by the key itself. On the phone, `Copy::check` opens the copy in a folder of its own and refuses it before anything is touched. `Ready::install` then writes the Keychain items and moves the database in place. If a step fails, it puts the old items back. `transfer::erase` uses the same step to put an empty database in place and to remove every key and session.

`transfer/link.rs` carries it. The QR code holds a random 32-byte secret, a port and the Mac's addresses. HKDF makes one key that proves the phone has the code and another that encrypts the copy with ChaCha20-Poly1305. The secret is used once, and the `Offer` ends when it is dropped, taken or 5 minutes old. The phone retries for 45 seconds, because iOS can refuse the first connections while it asks about the local network.

Keychain goes through the `Vault` trait, so tests use one in memory. Never let a test or a trial read the owner's real items. To try the phone's side in the Simulator, run `cargo test -p momoni-mobile --lib a_made_up_mac -- --ignored --nocapture`. It offers made-up accounts on this Mac for 10 minutes and prints the code to paste.

Check it with `cargo test -p momoni-mobile`, and with `sh assets.sh && exact check ios` in `apps/ios`. [Setup](setup.md#iphone-app) has the rest.

## Checks

Run `cargo fmt --all --check`, `cargo test --workspace --locked` and `./scripts/macos-app.sh --build-only`. Use `cargo test --workspace --locked -- --include-ignored` on a configured Mac to include local HTTPS and temporary Keychain tests. The restart test simulates a bank without real credentials.
