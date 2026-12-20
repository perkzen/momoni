# Personal wealth dashboard

Build a read-only macOS app for one person. Use Rust throughout, EUR as the reporting currency, and local storage. Start with OTP Slovenia, OTP INR, Revolut and Trade Republic. Confirm these assumptions with the first real account samples.

The first release should answer three questions at a glance.

- How much do I own, and how current is each balance?
- Where did my money go this month?
- How much of the change in my investments came from deposits versus market movements?

## 1. Test access before committing to providers

Create a small Rust command-line probe and a coverage report. Test one account at a time with the owner's explicit bank authorization. Begin with OTP personal. Use a provider sandbox for development, then verify actual account coverage. Keep the report free of credentials, balances and identifiers.

| Source | Test first | Fallback |
|---|---|---|
| OTP personal | Check Enable Banking production eligibility, balances, booked and pending transactions, history depth and refresh limits | Inspect a Bank@Net statement and support the available format |
| Revolut personal | Verify a provider for the actual account entity and currency accounts, including exchange and fee entries | Import a currency statement in Excel format |
| OTP INR | Check whether cash, holdings, identifiers, fills, fees and dividends are available separately from the payment account | Inspect available documents, then support verified formats or manual holdings and cash |
| Trade Republic | Check for supported read-only personal access and whether each refresh requires approval | Import cash statements, holdings snapshots and trade confirmations where available |
| Market prices | Match actual holdings by ISIN, venue and currency. Verify quote timestamps, coverage, delay and cost | Use last known price with date, or flag an unpriced asset |

For each source record recurring cost, data sent to third parties, permitted refresh frequency, consent expiry, history limits and failure behavior. Verify a second refresh after restarting the app. A successful login alone does not establish background access. If a provider requires a hosted backend, commercial agreement or sharing secrets with the client, defer it and use imports for the first release.

**Exit test** — Each source has a documented path or explicit manual fallback. Mark untested connections as unverified. Pick the first transaction format based on real samples.

## 2. Build one complete month of cash tracking

Use a Cargo workspace with a finance library, data adapters and a GPUI desktop app. Keep the initial structure small. Use rust_decimal for money and units, SQLite via rusqlite with SQLCipher for encrypted storage, macOS Keychain for keys and tokens, Tokio and reqwest for background work. Validate GPUI packaging and database encryption early.

- Start with synthetic fixtures and a minimal Swift-free GPUI window. Import one month from OTP and Revolut with a preview of rows, dates, currencies and rejected entries.
- Preserve original amounts, currency, dates, source references and booking status. Use provider IDs when available. Resolve ambiguous duplicates in review, preserving legitimate identical purchases.
- Keep balance snapshots separate from transaction history. Reconcile opening balance plus booked movements to closing balance per currency. Flag gaps rather than inventing history.
- Match transfers between owned accounts using amount, currency, dates and references. Handle exchange fees separately. Let the user confirm uncertain matches and undo decisions.
- Categorize locally using merchant rules and saved corrections. Support refunds, split purchases, cash withdrawals and an uncategorized queue. Merchant names suggest a category but cannot identify individual items.

**Exit test** — Import the same month twice and an overlapping statement. Totals stay unchanged. A €1,000 OTP to Revolut transfer adds zero spending, a €40 grocery purchase with a €10 refund adds €30, and a pending charge that settles appears once.

## 3. Add both investment accounts

- Capture dated positions and uninvested cash separately for each broker. Record buys, sales, dividends, credited interest, fees and contributions. Treat purchases as exchanges of cash for assets. Keep investment contributions outside household spending.
- Start from a dated snapshot and apply only later activity. Reconcile against the next snapshot. Never add a broker's total value to its underlying holdings.
- Convert values to EUR using dated FX rates. Retain original currency and price source. Group the same security across brokers while preserving separate account quantities.
- Track INR contributions separately. Keep interest estimates separate from credited cash. Defer tax calculations and annualized returns until sufficient history is verified.
- Show change in portfolio value less net external contributions for periods with complete data. Flag missing holdings or stale quotes. Show partial totals clearly.

**Exit test** — Moving €500 into a broker and buying €500 of an ETF leaves total wealth unchanged before fees or price moves. A €5 fee reduces wealth once. A price refresh changes valuation without changing units or cash.

## 4. Finish the desktop experience

Build a compact macOS sidebar, prominent amounts, restrained color, keyboard navigation and a privacy shortcut. Use an original layout inspired by the simplicity of Trade Republic and Revolut. Validate with realistic synthetic data before displaying private records.

| Screen | Main interaction |
|---|---|
| Overview | Scrub a wealth history chart, switch periods, inspect cash and investments by account |
| Spending | Select a month, drill from category to merchant to transaction, correct a category |
| Investments | Expand a holding to see broker split, price time, contributions and income |
| Activity | Search, filter, split, review possible duplicates and match transfers |
| Accounts | Import, refresh, reconnect, inspect missing history and last successful sync |

**Exit test** — With networking disabled, open the app, see all four last-known balances with dates, and trace a category total back to its source rows. Verify light and dark appearances, keyboard access, reduced motion and hidden amounts.

## 5. Automate only verified connections

- Add one read-only connector at a time. Use bank-hosted authorization. Keep credentials out of logs, source control and fixtures. Avoid storing banking passwords.
- Schedule around provider limits and consent. Let the user request a refresh where supported. Retry transient errors with backoff. Pause on expired consent and offer reconnection.
- Run locally while the app or optional menu bar helper is active. Catch up after sleep or offline time. No continuous sync while the Mac is off.
- Refresh quotes independently of account data. Show separate times for holdings, prices and cash. Never infer a completed investment purchase from a bank transfer.
- Add an optional watched folder for verified statement formats. Preview unknown layouts. Keep the last good data if parsing or reconciliation fails.

**Exit test** — Exercise expired consent, rate limiting, sleep and wake, network failure, malformed imports and interrupted writes. Repeated syncs never duplicate transactions or replace unavailable balances with zero.

## 6. Personal release and later additions

Test encrypted backup and restore, schema migrations, token removal and local data deletion. Package a macOS app and test launch on the target Mac. Verify that only authorized providers and selected quote services receive network requests.

After a month of daily use, prioritize recurring payments, budgets, a money-flow diagram and a Rust menu bar summary. Native Apple desktop widgets would require a separate SwiftUI extension and are outside the Rust-only plan.

## Starting references

- [OTP Open Banking](https://www.otpbanka.si/psd2) and [OTP INR](https://www.otpbanka.si/inr)
- [Enable Banking personal access and session limits](https://enablebanking.com/docs/faq/)
- [Revolut currency statements](https://help.revolut.com/en-SI/help/profile-and-plan/managing-my-account/account-statement-per-chosen-currency/)
- [Trade Republic securities documents](https://support.traderepublic.com/en-si/845-Where-can-I-find-my-securities-statement) and [Finary's explanation of refresh limitations](https://help.finary.com/en/articles/6518724-manual-update-required)
