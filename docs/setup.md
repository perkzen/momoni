# Set up Momoni

[← Back to the README](../README.md)

- [Build and run](#build-and-run)
- [Automatic return on macOS](#automatic-return-on-macos)
- [Connect Revolut, OTP banka or Trade Republic](#connect-revolut-otp-banka-or-trade-republic)
- [Transaction sync for OTP and Revolut](#transaction-sync-for-otp-and-revolut)
- [Trade Republic statements from Gmail](#trade-republic-statements-from-gmail)
- [Experimental Trade Republic sync](#experimental-trade-republic-sync)

## Build and run

Install Xcode with its command-line tools and Rust via rustup. The project pins the compiler and dependencies. GPUI compiles Metal shaders at runtime.

```sh
./scripts/macos-app.sh
```

The script builds and signs `target/Momoni.app` with its Dock icon. Opening it again focuses the running instance. Quit and reopen to load a rebuilt binary. Use `--build-only` to package without launching.

To keep the same app identity for Keychain access across rebuilds, run `security find-identity -v -p codesigning` and choose your Apple Development certificate. Set its 40-character fingerprint with `git config --local momoni.signingIdentity YOUR_FINGERPRINT` in this checkout. Only the local Git configuration stores that choice. Without a configured identity the script signs ad hoc, which can trigger new prompts after code changes. If a configured certificate expires, update the fingerprint before rebuilding. macOS may ask once per saved bank when switching identities.

Run the checks with `cargo test --workspace --locked` and `cargo fmt --all --check`.

## Automatic return on macOS

Run `./scripts/setup-callback.sh` once before connecting. It generates a non-CA TLS certificate valid for 365 days for 127.0.0.1 and asks macOS to trust it for SSL in the login keychain. The local key stays in `~/.config/momoni/loopback`, separate from the bank signing key. The listener binds only to 127.0.0.1:28787 while approval is pending, for up to five minutes. Run `cargo test -p momoni trusted_loopback -- --ignored` with that port free to check the local setup.

To remove trust, run `security remove-trusted-cert "$HOME/.config/momoni/loopback/server.der"` before removing the loopback directory. To renew, remove trust and move the old directory aside, then run setup again. Without setup or after timeout, **Paste return URL** remains available. Only paste the current redirect in Momoni. Clipboard history may retain copies.

## Connect Revolut, OTP banka or Trade Republic

1. Use [Enable Banking's control panel](https://enablebanking.com/cp/applications) to register Momoni for **Production**, with a browser-generated key. Register this exact redirect URL `https://127.0.0.1:28787/otp`. The provider may require contact information and hosted privacy and terms URLs. Follow its [registration requirements](https://enablebanking.com/docs/api/control-panel/).
2. Keep the original UUID-named PEM file private and outside the repo. Use **Activate by linking accounts**, choose Revolut, OTP banka or Trade Republic in Slovenia and link the EUR accounts you want to use. [Account linking](https://enablebanking.com/docs/api/linked-accounts/) activates restricted access. The app needs separate consent.
3. Select the same bank and click **Continue**. If there is exactly one PEM in `~/.config/momoni/`, Momoni uses it automatically. Otherwise select the key when prompted. The app signs requests locally. Verify the provider and bank pages and review the actual consent scope before approving. Momoni requests the maximum access period advertised by the bank for balances and, for OTP and Revolut, read-only transaction history. It never requests payments.
4. Approve in your browser. With local HTTPS configured, Momoni comes back to the foreground automatically. If several accessible EUR accounts are shared, check one or more in Momoni and click **Import**. Never share a return URL or bypass a certificate warning.
5. In Settings → Integrations, open the **•••** menu. **Manage accounts** controls which imported accounts appear in Overview and count toward total cash. Hidden accounts keep their history and still refresh. **Refresh** updates all selected accounts for that bank while the session is valid. **Disconnect** deletes the selected bank’s saved session, transaction history and balances on this Mac after confirmation. It leaves provider consent and the original PEM file intact. For OTP or Revolut, use **Renew access** or **Enable transactions** to refresh consent without disconnecting.

The app prefers booked EUR balances and labels available balances separately. On restart, Overview immediately shows last known balances from `~/Library/Application Support/Momoni/balances.sqlite3`. This is a private, unencrypted SQLite file. Momoni asks each linked bank again when its last answer is more than six hours old, on launch and while it is open, with the session from macOS Keychain. Each account shows its last successful local update time. Failed checks preserve cached amounts and timestamps. Keep the original PEM in place. macOS may ask for Keychain access after a rebuild. Investment access is never requested through Enable Banking.

## Transaction sync for OTP and Revolut

Existing balance-only connections keep working. Choose **Settings → Integrations → ••• → Enable transactions** separately for each bank and approve the same accounts. Renewals match unique masked account labels and preserve account order and visibility. A mismatch stops the import. Bank approval can supersede an earlier consent.

Overview lists the latest booked EUR transactions for visible accounts, including transfers. Transactions has the full list. A debit is not necessarily spending. The app requests a rolling 90-day snapshot at approval, on manual refresh and about every six hours while open. Reopening the app does not ask again sooner. [Many banks allow four automatic requests per day](https://enablebanking.com/docs/faq/). After a refusal, Settings shows **Paused** and Momoni waits six hours. **Refresh** tells the bank that you asked for it yourself, which may work sooner. Banks may return shorter histories. Each successful import replaces the previous snapshot per account. A failed page keeps the last snapshot. The database is local and unencrypted.

## Trade Republic statements from Gmail

Trade Republic can email duplicate statements. Momoni reads the account statements among them, so card payments, transfers and interest appear in Transactions and Spending. Connect Trade Republic first.

1. In Gmail, create a label named `Momoni` and a filter that adds it to Trade Republic’s statement emails. Apply the filter to existing emails too.
2. Turn on 2-Step Verification for the Google account and [create an app password](https://myaccount.google.com/apppasswords).
3. In Settings → Integrations → Gmail, choose **Connect** and enter the address and app password. If the PDFs are locked, choose **Add password**.

Momoni checks the label on startup, every 30 minutes while open and when you choose **Check now**. It opens the label read-only and accepts only emails whose Trade Republic signature Google confirmed. An app password opens the whole mailbox, so the limit to one label is Momoni’s own. Revoke the password in your Google account at any time.

A statement is imported only when every payment and all totals add up. Overlapping statements do not count a payment twice. Buying and selling investments counts as a transfer, not as spending. Trade confirmations are not imported. The reader knows the English, German, Italian and Spanish layouts and was built from public samples, so a new layout is refused, not guessed. It has not been tried with a real emailed statement yet.

**Disconnect** removes the passwords from Keychain and keeps the imported payments. Disconnecting Trade Republic removes the payments.

## Experimental Trade Republic sync

Settings → Integrations → Trade Republic → Unofficial sync is a separate opt-in path. Section 2.3 of the [Slovenian agreement](https://assets.traderepublic.com/assets/files/CA_SI-en.pdf) prohibits unofficial access and allows account termination. The connector only requests data, but the web session may have trading privileges. The protocol is undocumented and live compatibility is unverified. [pytr](https://github.com/pytr-org/pytr) was the protocol reference.

The native macOS prompts send the phone number and PIN to Trade Republic for mobile push approval. Authenticator-code accounts are unsupported. Momoni saves the session in Keychain. It fetches EUR cash and up to five recent timeline pages on connection, startup, manual refresh and every 30 minutes while open. A failed refresh pauses periodic sync until a successful check. Disconnect removes the local session and history. Revoke the session with Trade Republic separately.

Overview shows recognized EUR purchases, refunds, interest and Saveback events with their timeline titles. Net card spend covers only settled purchases less refunds in this snapshot. Unrecognized events, missing amounts, non-EUR entries and older activity may be absent. Activity is replaced on each successful snapshot and stored in the same unencrypted local database as balances.
