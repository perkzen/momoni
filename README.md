# Momoni

A macOS wealth dashboard prototype in Rust and GPUI. It starts on Integrations with no sample data. Connect a personal Revolut, OTP banka or Trade Republic account through Enable Banking in Slovenia for a read-only EUR balance check.

## Run locally

Install Xcode with its command-line tools and Rust via rustup. The project pins the compiler and dependencies. GPUI compiles Metal shaders at runtime.

```sh
./scripts/macos-app.sh
```

The script builds and ad-hoc signs `target/Momoni.app` with its Dock icon. Opening it again focuses the running instance. Quit and reopen to load a rebuilt binary. Use `--build-only` to package without launching.

The sidebar switches between Integrations and Overview. The first successful balance fetch opens Overview. Totals include one EUR balance per connected bank. Only connected EUR cash balances are included. No investment holdings or manual entries are used.

Run the checks with `cargo test --workspace --locked` and `cargo fmt --all --check`. See [the architecture guide](docs/architecture.md) for workspace boundaries, SQLite migrations and adding banks. See [the build plan](BUILD_PLAN.md) for future integrations.

## Connect Revolut, OTP banka or Trade Republic

1. Use [Enable Banking's control panel](https://enablebanking.com/cp/applications) to register Momoni for **Production**, with a browser-generated key. Register this exact redirect URL `https://127.0.0.1:28787/otp`. The provider may require contact information and hosted privacy and terms URLs. Follow its [registration requirements](https://enablebanking.com/docs/api/control-panel/).
2. Keep the original UUID-named PEM file private and outside the repo. Use **Activate by linking accounts**, choose Revolut, OTP banka or Trade Republic in Slovenia and link just one EUR current account. [Account linking](https://enablebanking.com/docs/api/linked-accounts/) activates restricted access. The app needs separate consent.
3. Select the same bank and click **Continue**. If there is exactly one PEM in `~/.config/momoni/`, Momoni uses it automatically. Otherwise select the key when prompted. The app signs requests locally. Verify the provider and bank pages and review the actual consent scope before approving. Momoni requests an hour of balance access with transactions disabled. It never requests payments.
4. When the browser returns to 127.0.0.1, a connection error is expected because this prototype runs no web server. Copy the full address from the address bar and immediately click **Paste return URL** in Momoni. Do not bypass browser security warnings or share this URL. It contains a short-lived authorization code. The app clears a matching URL from the clipboard, but clipboard history and browser history may retain it.
5. On Integrations, **Refresh** requests another balance while the session is valid. **Clear locally** or quitting discards the in-memory connection. This does not revoke provider consent or remove the original PEM file. Reconnect after expiry.

The app prefers booked EUR balances and labels available balances separately. Balance history lives in an in-memory SQLite database and disappears on quit. No background refresh or investment access is included.

[Privacy notice](privacy.md) · [Terms of use](terms.md)

Provider marks are embedded as SVGs. Revolut uses the [Simple Icons mark](https://simpleicons.org/?q=revolut), OTP uses the symbol from [OTP banka’s header](https://www.otpbanka.si/), and Trade Republic is redrawn from its [official site icon](https://traderepublic.com/favicon.ico). The marks belong to their respective owners.
