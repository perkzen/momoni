# Momoni

A macOS wealth dashboard prototype in Rust and GPUI. It opens Settings on first use and Overview when saved accounts exist. Connect a personal Revolut, OTP banka or Trade Republic account through Enable Banking in Slovenia for a read-only EUR balance check.

## Run locally

Install Xcode with its command-line tools and Rust via rustup. The project pins the compiler and dependencies. GPUI compiles Metal shaders at runtime.

```sh
./scripts/macos-app.sh
```

The script builds and signs `target/Momoni.app` with its Dock icon. Opening it again focuses the running instance. Quit and reopen to load a rebuilt binary. Use `--build-only` to package without launching.

To keep the same app identity for Keychain access across rebuilds, run `security find-identity -v -p codesigning` and choose your Apple Development certificate. Set its 40-character fingerprint with `git config --local momoni.signingIdentity YOUR_FINGERPRINT` in this checkout. Only the local Git configuration stores that choice. Without a configured identity the script signs ad hoc, which can trigger new prompts after code changes. If a configured certificate expires, update the fingerprint before rebuilding. macOS may ask once per saved bank when switching identities.

Click the Momoni logo or press **⌘B** to expand or collapse the sidebar. Overview, Transactions and Spending are at the top, with Settings at the bottom. Settings groups bank integrations and security. Touch ID and PIN locking are planned and currently unavailable. The first successful balance fetch opens Overview. Totals include each selected EUR cash account once. No investment holdings or manual entries are used.

Overview charts total cash over the last 30 or 90 days. The chart leaves earlier dates blank when the shared history starts later. Hover over the chart to read a day. Past days are estimates, worked back from the current balances through booked transactions. The chart is hidden when a visible account has no balance or no matching OTP or Revolut activity, or when there are fewer than 14 days of history. Below it are your accounts, this month's spending, expected subscription charges and the latest transactions. Click a category, charge or transaction to open it in Spending or Transactions.

Run the checks with `cargo test --workspace --locked` and `cargo fmt --all --check`. See [the architecture guide](docs/architecture.md) for workspace boundaries, SQLite migrations and adding banks. See [the build plan](BUILD_PLAN.md) for future integrations.

## Automatic return on macOS

Run `./scripts/setup-callback.sh` once before connecting. It generates a non-CA TLS certificate valid for 365 days for 127.0.0.1 and asks macOS to trust it for SSL in the login keychain. The local key stays in `~/.config/momoni/loopback`, separate from the bank signing key. The listener binds only to 127.0.0.1:28787 while approval is pending, for up to five minutes. Run `cargo test -p momoni trusted_loopback -- --ignored` with that port free to check the local setup.

To remove trust, run `security remove-trusted-cert "$HOME/.config/momoni/loopback/server.der"` before removing the loopback directory. To renew, remove trust and move the old directory aside, then run setup again. Without setup or after timeout, **Paste return URL** remains available. Only paste the current redirect in Momoni. Clipboard history may retain copies.

## Connect Revolut, OTP banka or Trade Republic

1. Use [Enable Banking's control panel](https://enablebanking.com/cp/applications) to register Momoni for **Production**, with a browser-generated key. Register this exact redirect URL `https://127.0.0.1:28787/otp`. The provider may require contact information and hosted privacy and terms URLs. Follow its [registration requirements](https://enablebanking.com/docs/api/control-panel/).
2. Keep the original UUID-named PEM file private and outside the repo. Use **Activate by linking accounts**, choose Revolut, OTP banka or Trade Republic in Slovenia and link the EUR accounts you want to use. [Account linking](https://enablebanking.com/docs/api/linked-accounts/) activates restricted access. The app needs separate consent.
3. Select the same bank and click **Continue**. If there is exactly one PEM in `~/.config/momoni/`, Momoni uses it automatically. Otherwise select the key when prompted. The app signs requests locally. Verify the provider and bank pages and review the actual consent scope before approving. Momoni requests the maximum access period advertised by the bank for balances and, for OTP and Revolut, read-only transaction history. It never requests payments.
4. Approve in your browser. With local HTTPS configured, Momoni comes back to the foreground automatically. If several accessible EUR accounts are shared, check one or more in Momoni and click **Import**. Never share a return URL or bypass a certificate warning.
5. In Settings → Integrations, open the **•••** menu. **Manage accounts** controls which imported accounts appear in Overview and count toward total cash. Hidden accounts keep their history and still refresh. **Refresh** updates all selected accounts for that bank while the session is valid. **Disconnect** deletes the selected bank’s saved session, transaction history and balances on this Mac after confirmation. It leaves provider consent and the original PEM file intact. For OTP or Revolut, use **Renew access** or **Enable transactions** to refresh consent without disconnecting.

The app prefers booked EUR balances and labels available balances separately. On restart, Overview immediately shows last known balances from `~/Library/Application Support/Momoni/balances.sqlite3`. This is a private, unencrypted SQLite file. Momoni checks each linked bank once on startup by refreshing the selected balances with the session from macOS Keychain. Each account shows its last successful local update time. Failed checks preserve cached amounts and timestamps. Keep the original PEM in place. macOS may ask for Keychain access after a rebuild. Investment access is never requested through Enable Banking.

## Transaction sync for OTP and Revolut

Existing balance-only connections keep working. Choose **Settings → Integrations → ••• → Enable transactions** separately for each bank and approve the same accounts. Renewals match unique masked account labels and preserve account order and visibility. A mismatch stops the import. Bank approval can supersede an earlier consent.

Overview lists the latest booked EUR transactions for visible accounts, including transfers. Transactions has the full list. A debit is not necessarily spending. The app requests a rolling 90-day snapshot at approval, startup, manual refresh and roughly every six hours while open. Banks may return shorter histories. Each successful import replaces the previous snapshot per account. A failed page keeps the last snapshot. The database is local and unencrypted.

[Privacy notice](privacy.md) · [Terms of use](terms.md)

Provider marks are embedded as SVGs. Revolut uses the [Simple Icons mark](https://simpleicons.org/?q=revolut), OTP uses the symbol from [OTP banka’s header](https://www.otpbanka.si/), and Trade Republic is redrawn from its [official site icon](https://traderepublic.com/favicon.ico). The marks belong to their respective owners.

## Experimental Trade Republic sync

Settings → Integrations → Trade Republic → Unofficial sync is a separate opt-in path. Section 2.3 of the [Slovenian agreement](https://assets.traderepublic.com/assets/files/CA_SI-en.pdf) prohibits unofficial access and allows account termination. The connector only requests data, but the web session may have trading privileges. The protocol is undocumented and live compatibility is unverified. [pytr](https://github.com/pytr-org/pytr) was the protocol reference.

The native macOS prompts send the phone number and PIN to Trade Republic for mobile push approval. Authenticator-code accounts are unsupported. Momoni saves the session in Keychain. It fetches EUR cash and up to five recent timeline pages on connection, startup, manual refresh and every 30 minutes while open. A failed refresh pauses periodic sync until a successful check. Disconnect removes the local session and history. Revoke the session with Trade Republic separately.

Overview shows recognized EUR purchases, refunds, interest and Saveback events with their timeline titles. Net card spend covers only settled purchases less refunds in this snapshot. Unrecognized events, missing amounts, non-EUR entries and older activity may be absent. Activity is replaced on each successful snapshot and stored in the same unencrypted local database as balances.

## Transactions and Spending

Use Transactions to enable each bank separately, filter by account or month, and search by title, amount or category. Scroll to browse all matching saved transactions. Only nearby rows are rendered, and scrolling does not contact the bank. Select a row to change the category for matching names and payment direction on that account. Use the arrow keys and Enter or click a category. **Reset to automatic** removes the correction. Escape closes the picker without saving. Rules survive refreshes and are deleted when disconnecting that bank.

Spending opens on **Flow**, a Sankey chart of booked EUR spending by category and merchant. Hover over a ribbon to highlight its path. Click a category, a merchant or a group such as **+3** to zoom into it. The payments behind the current view are listed below the chart. Use the path above the total, the back button or Escape to step out. Switch to **Daily** and click a bar to open that day. Select a payment to change its category in place, or choose **Open in Transactions** for the full list.

**People** collects payments to private persons and **Bank** collects payments and fees to a bank. Names decide this, so correct a mistake with a category. Choose Transfer for money that should not count as spending. Transfers between your own accounts show both banks, for example **Revolut → Trade Republic**.

**Subscriptions** lists services that charge a steady amount on a regular cycle, with the account, next expected date and any price change. Regular bills such as taxes are totaled separately. A known subscription service with a single charge appears under **Charged once so far**. Next dates are estimates from past charges.

On Spending and Transactions, Tab moves between filters. Enter or Space opens the focused menu, the arrow keys move through the options, and Home and End jump to the first and last choices. Enter selects and Escape closes the menu. Keyboard selection is immediate. The charts and menus respect the macOS Reduce Motion setting at launch.

The first and current months in the rolling 90-day window may be partial. The current month compares spending through today with the same period last month when available. Identified transfers are excluded and refunds are shown separately. Net cash flow equals income, refunds and money from people minus spending. Savings rate divides net cash flow by income. Money received from people is shown separately from income. Transfers are detected when the counterparty IBAN matches an imported account, or when the payee has the same name as the holder of your linked accounts. Trade Republic is identified by its German bank code. Missing identifiers, transfers to unlinked accounts and unlabeled refunds may require manual corrections.
