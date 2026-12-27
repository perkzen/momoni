# Set up Momoni

[← Back to the README](../README.md)

- [Build and run](#build-and-run)
- [Automatic return on macOS](#automatic-return-on-macos)
- [Connect Revolut or OTP banka](#connect-revolut-or-otp-banka)
- [Transaction sync for OTP and Revolut](#transaction-sync-for-otp-and-revolut)
- [Import Trade Republic](#import-trade-republic)
- [Connect Binance](#connect-binance)
- [iPhone app](#iphone-app)

## Build and run

### With Homebrew

```sh
brew install perkzen/tap/momoni
momoni
```

Homebrew builds the app from source and keeps it in its own folder, not in Applications. Run `momoni` to open it. To update, quit Momoni and run `brew upgrade momoni`. Every version has a new signature, so macOS may ask for Keychain access again after an update. Momoni keeps its bank sessions and the PIN there, so choose **Always Allow**.

`brew uninstall momoni` removes the app. Your data stays in `~/Library/Application Support/Momoni`.

### From a checkout

Install Apple's command-line tools with `xcode-select --install`, and Rust via rustup. The project pins the compiler and dependencies. GPUI compiles Metal shaders at runtime.

```sh
./scripts/macos-app.sh
```

The script builds and signs `target/Momoni.app` with its Dock icon. Opening it again focuses the running instance. Quit and reopen to load a rebuilt binary. Use `--build-only` to package without launching.

To keep the same app identity for Keychain access across rebuilds, run `security find-identity -v -p codesigning` and choose your Apple Development certificate. Set its 40-character fingerprint with `git config --local momoni.signingIdentity YOUR_FINGERPRINT` in this checkout. Only the local Git configuration stores that choice. Without a configured identity the script signs ad hoc, which can trigger new prompts after code changes. If a configured certificate expires, update the fingerprint before rebuilding. macOS may ask once per saved bank when switching identities.

Run the checks with `cargo test --workspace --locked` and `cargo fmt --all --check`.

## Automatic return on macOS

Run `./scripts/setup-callback.sh` once before connecting, or `momoni-setup-callback` if you installed with Homebrew. It generates a non-CA TLS certificate valid for 365 days for 127.0.0.1 and asks macOS to trust it for SSL in the login keychain. The local key stays in `~/.config/momoni/loopback`, separate from the bank signing key. The listener binds only to 127.0.0.1:28787 while approval is pending, for up to five minutes. Run `cargo test -p momoni trusted_loopback -- --ignored` with that port free to check the local setup.

To remove trust, run `security remove-trusted-cert "$HOME/.config/momoni/loopback/server.der"` before removing the loopback directory. To renew, remove trust and move the old directory aside, then run setup again. Without setup or after timeout, **Paste return URL** remains available. Only paste the current redirect in Momoni. Clipboard history may retain copies.

## Connect Revolut or OTP banka

1. Use [Enable Banking's control panel](https://enablebanking.com/cp/applications) to register Momoni for **Production**, with a browser-generated key. Register this exact redirect URL `https://127.0.0.1:28787/otp`. The provider may require contact information and hosted privacy and terms URLs. Follow its [registration requirements](https://enablebanking.com/docs/api/control-panel/).
2. Keep the original UUID-named PEM file private and outside the repo. Use **Activate by linking accounts**, choose Revolut or OTP banka in Slovenia and link the EUR accounts you want to use. [Account linking](https://enablebanking.com/docs/api/linked-accounts/) activates restricted access. The app needs separate consent.
3. Select the same bank and click **Continue**. If there is exactly one PEM in `~/.config/momoni/`, Momoni uses it automatically. Otherwise select the key when prompted. The app signs requests locally. Verify the provider and bank pages and review the actual consent scope before approving. Momoni requests the maximum access period advertised by the bank for balances and read-only transaction history. It never requests payments.
4. Approve in your browser. With local HTTPS configured, Momoni comes back to the foreground automatically. If several accessible EUR accounts are shared, check one or more in Momoni and click **Import**. Never share a return URL or bypass a certificate warning.
5. In Settings → Integrations, open the **•••** menu. **Manage accounts** controls which imported accounts appear in Overview and count toward total cash. Hidden accounts keep their history and still refresh. **Refresh** updates all selected accounts for that bank while the session is valid. **Disconnect** deletes the selected bank’s saved session, transaction history and balances on this Mac after confirmation. It leaves provider consent and the original PEM file intact. Use **Renew access** or **Enable transactions** to refresh consent without disconnecting.

The app uses the booked EUR balance, which leaves out pending payments. If a bank only sends an available balance, Momoni shows that one, and pending payments may already be taken off. On restart, Overview immediately shows last known balances from `~/Library/Application Support/Momoni/balances.sqlite3`. This is a private, unencrypted SQLite file. Momoni asks each linked bank again when its last answer is more than six hours old, on launch and while it is open, with the session from macOS Keychain. Each account shows its last successful local update time. Failed checks preserve cached amounts and timestamps. Keep the original PEM in place. macOS may ask for Keychain access after a rebuild. Investment access is never requested through Enable Banking.

## Transaction sync for OTP and Revolut

Existing balance-only connections keep working. Choose **Settings → Integrations → ••• → Enable transactions** separately for each bank and approve the same accounts. Renewals match unique masked account labels and preserve account order and visibility. A mismatch stops the import. Bank approval can supersede an earlier consent.

Overview lists the latest EUR transactions for visible accounts, including transfers. Transactions has the full list. A debit is not necessarily spending. Right after an approval the app asks for the full history, because [many banks share it only for about an hour](https://enablebanking.com/docs/faq/). If the bank refuses, it asks for 90 days, and **Refresh** tries the full history again within that hour. Later it asks for the last 90 days, on manual refresh and about every six hours while open. To get the full history for a bank you connected earlier, choose **Renew access** in Settings → Integrations. Do not disconnect, since that deletes the saved payments. Reopening the app does not ask again sooner. [Many banks allow four automatic requests per day](https://enablebanking.com/docs/faq/). After a refusal, Settings shows **Paused** and Momoni waits six hours. **Refresh** tells the bank that you asked for it yourself, which may work sooner. How far back a bank goes is its own choice. Payments the bank has not booked yet show as **Pending** if it shares them, sometimes even when its own app already calls them done. They count as spending right away, and the amount can still change. Your balance is what the bank reports, and pending money in counts once booked. Each answer updates the payments of the last weeks. Booked payments that the bank no longer shares stay in Momoni. A failed page changes nothing. The database is local and unencrypted.

## Import Trade Republic

Trade Republic has no connection that works for every account, so Momoni reads the transaction export from its app. Enable Banking is not needed.

1. In the Trade Republic app, open **Profile → Statements → Transaction export**, choose all transactions and create the CSV file. Names can differ between app versions.
2. Send the file to your Mac and drop it anywhere on the Momoni window. You can also choose **Import** next to Trade Republic in Settings → Integrations, or [ask your AI agent](guide.md#ai-agents) to import it.
3. To update later, export again and drop the new file. Exports may overlap, because each payment has its own ID and counts once.

The export has no balance, so Momoni adds up all payments and shows the result as **Uninvested cash**. Shares are not part of it. Compare it with your cash in the Trade Republic app after the first import. Choose all transactions, because an export that starts later gives a balance that is too low or too high. Momoni refuses a first export when the account would be overdrawn, and a later one that shares no payment with those already imported or misses older purchases. A refused file changes nothing.

Card payments, transfers and interest appear in Transactions and Spending. Buying and selling investments counts as a transfer, not as spending. The shares themselves appear in Investments, worked out from the purchases and sales in the export. [How it works](guide.md#trade-republic-shares).

Momoni reads the file on your Mac and does not keep a copy. The payments and trades are saved in the same local database as the rest. **Remove** in the **•••** menu deletes them.

## Connect Binance

Open **Settings → Integrations** and click **Connect** next to Binance. Momoni shows the steps for a key that can only read. Paste the key only into Momoni, never into a chat, an issue or a file in the repo. [How it works](guide.md#binance).

## iPhone app

The iPhone app has the Mac app's pages, laid out for a phone. Its data comes [from your Mac](#copy-everything-from-your-mac). It has been installed and opened on a real iPhone. Everything else has been tried only in the iOS Simulator with made-up data, so scanning with the camera and using a real bank have not been tried.

Tap the page's name in the bar at the bottom to go back to that page from Settings, or to the top of it. Press and hold it to choose another page. Swipe right on a page, but not on a chart, to go back to what you had open before.

It has no AI agent access and cannot start OTP INR tracking. The total cash chart has fixed periods only. To read a chart, slide a finger across it.

### Run it in the Simulator

It is built with [Exact](https://github.com/expo/exact), written against commit `6649fc9ed0`. You need a Mac with Apple silicon, Xcode with an iOS Simulator runtime, Rust via rustup and [Bun](https://bun.sh).

Install Exact from a clone, and keep the clone because `exact` builds from it:

```sh
git clone https://github.com/expo/exact.git
cd exact
git checkout 6649fc9ed0
bun install --frozen-lockfile
cargo install --locked --path cli
```

Then, in this repository:

```sh
cd apps/ios
rustup target add aarch64-apple-ios-sim
sh assets.sh
exact dev ios
```

`assets.sh` copies the icons and logos from the Mac app. Run it again when they change.

To try the app with made-up accounts, create a file named `demo` in its data folder, then close and reopen the app. `exact dev ios` prints the bundle ID. Only Simulator builds read this file.

```sh
data=$(xcrun simctl get_app_container booted BUNDLE_ID data)
mkdir -p "$data/Library/Application Support/modules/momoni"
touch "$data/Library/Application Support/modules/momoni/demo"
```

### Install it on your iPhone

You need an Apple Development certificate and a development provisioning profile that covers your phone and the bundle ID in `apps/ios/app.json`. Change that ID to one of your own. A free Apple account works, but its profile ends after 7 days. Then make a new one and install again over the app, which keeps its data.

In the Exact clone, build the host app once:

```sh
rustup target add aarch64-apple-ios
cargo run --locked --release -p exact-apple-tool -- pack-dev-device ../ios-host-device
```

In `apps/ios`, add the same Rust target, then build and sign. `security find-identity -v -p codesigning` lists your certificates, and `xcrun devicectl list devices` your phones.

```sh
rustup target add aarch64-apple-ios
exact build ios --sdk device --host-pack /path/to/ios-host-device \
  --sign-identity FINGERPRINT --provisioning-profile PATH
xcrun devicectl device install app --device UDID .exact/build/ios/device-signed/Momoni.app
```

### Copy everything from your Mac

This brings your accounts, history, categories, bank access, Enable Banking key and Binance key to the phone, so you do not set anything up again. It replaces what Momoni has on the iPhone, except its PIN and, after the first time, its theme and background. Both devices need the same version of Momoni and the same Wi-Fi.

1. On the Mac, open **Settings → iPhone** and click **Show code**. Confirm with Touch ID or your password.
2. On the iPhone, open **Settings → Mac app** and tap **Copy**. Tap **Scan code** and point the camera at the Mac.
3. If iOS asks whether Momoni may find devices on your local network, allow it. If macOS asks whether Momoni may accept incoming connections, allow that too.

The code works once, for 5 minutes. It opens all your accounts, so do not share it. In the Simulator, which has no camera, choose **Copy code** on the Mac and **Paste code instead** in the app. [What is sent and how](../privacy.md#copy-from-the-mac).

It is a copy, not a sync. Later changes on one device do not reach the other. To update the phone, copy again.

Both devices use the same approval at the bank. When it ends, choose **Renew access** on the Mac and copy again. Enable Banking ties an approval to your key, so the same key should work on both, but this has not been tried with a real bank. Both devices ask the bank separately. The iPhone app asks only while you have it open and tells the bank so, so that its requests do not use up the few automatic ones that many banks allow per day.

### Settings on the iPhone

Settings is a short list. **Mac app** has the copy from your Mac and **Remove all data**, **Appearance** the theme and the background, and **App lock** the PIN and Face ID. Banks, keys, the Trade Republic export, share prices and which accounts to show are set on the Mac. Change them there and copy again. When a bank needs you, an amber dot marks **Mac app**, and what to do is inside.

**Remove all data** deletes the accounts, history and keys from the iPhone and keeps the app lock and the look. Your Mac keeps everything. Do this and turn off the app lock before you delete the app, because iOS can keep Keychain items of an app that is gone.
