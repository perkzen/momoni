# Momoni

A macOS wealth dashboard prototype in Rust and GPUI. It starts on Integrations with no sample data. Connect a personal Revolut or OTP banka account through Enable Banking in Slovenia for a read-only EUR balance check.

## Run locally

Install Xcode with its command-line tools and Rust via rustup. The project pins the compiler and dependencies. GPUI compiles Metal shaders at runtime.

```sh
cargo run --locked
```

The sidebar switches between Integrations and Overview. The first successful balance fetch opens Overview. Totals include one EUR balance per connected bank. Trade Republic supports manual EUR entries. Choose Add manually and enter cash and invested value separately, excluding cash from the latter. Tab switches fields, Enter saves and Escape cancels. Edit balance lets you update or remove an entry. Manual balances stay in memory until the app quits.

Run the checks with `cargo test --locked` and `cargo fmt --check`. See [the build plan](BUILD_PLAN.md) for future integrations.

## Connect Revolut or OTP banka

1. Use [Enable Banking's control panel](https://enablebanking.com/cp/applications) to register Momoni for **Production**, with a browser-generated key. Register this exact redirect URL `https://127.0.0.1:28787/otp`. The provider may require contact information and hosted privacy and terms URLs. Follow its [registration requirements](https://enablebanking.com/docs/api/control-panel/).
2. Keep the original UUID-named PEM file private and outside the repo. Use **Activate by linking accounts**, choose Revolut or OTP banka in Slovenia and link just one EUR current account. [Account linking](https://enablebanking.com/docs/api/linked-accounts/) activates restricted access. The app needs separate consent.
3. Click **Connect** beside the same bank. If there is exactly one PEM in `~/.config/momoni/`, Momoni uses it automatically. Otherwise select the key when prompted. The app signs requests locally. Verify the provider and bank pages and review the actual consent scope before approving. Momoni requests an hour of balance access with transactions disabled. It never requests payments.
4. When the browser returns to 127.0.0.1, a connection error is expected because this prototype runs no web server. Copy the full address from the address bar and immediately click **Paste return URL** in Momoni. Do not bypass browser security warnings or share this URL. It contains a short-lived authorization code. The app clears a matching URL from the clipboard, but clipboard history and browser history may retain it.
5. On Integrations, **Refresh** requests another balance while the session is valid. **Clear locally** or quitting discards the in-memory connection. This does not revoke provider consent or remove the original PEM file. Reconnect after expiry.

The app prefers booked EUR balances and labels available balances separately. No background refresh, investment access or persistent financial storage is included.

[Privacy notice](privacy.md) · [Terms of use](terms.md)

Provider icons come from [Revolut](https://apps.apple.com/si/app/id932493382), [OTP banka](https://www.otpbanka.si/favicon.ico) and [Trade Republic](https://traderepublic.com/favicon.ico).
