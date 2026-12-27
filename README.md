<p align="center">
  <img src="docs/images/banner.webp" alt="Momoni. Your bank accounts in one place, on your Mac." width="100%">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/macOS-101114?style=flat-square&logo=apple&logoColor=white" alt="macOS">
  <img src="https://img.shields.io/badge/Rust-1.100-101114?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.100">
  <img src="https://img.shields.io/badge/UI-GPUI-101114?style=flat-square" alt="Built with GPUI">
  <img src="https://img.shields.io/badge/bank_access-read--only-2f9e84?style=flat-square" alt="Read-only bank access">
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> &nbsp;·&nbsp;
  <a href="docs/setup.md">Connect a bank</a> &nbsp;·&nbsp;
  <a href="docs/guide.md">User guide</a> &nbsp;·&nbsp;
  <a href="docs/architecture.md">Architecture</a>
</p>

Momoni is a native Mac app that shows your bank balances, where your money goes and which subscriptions are coming up. It reads your accounts and keeps the data on your Mac. It never makes payments.

https://github.com/user-attachments/assets/fa1d9411-7357-4e3a-93ac-5682f5defbba

<p align="center"><sub>Momoni in 56 seconds. Turn the sound on in the player. All data is made up.</sub></p>

## See where your money goes

Every euro you spend runs from your monthly total to a category and then to a shop. Hover over a ribbon to follow it, or click to open it and see the payments behind it.

<p align="center">
  <img src="docs/images/spending-flow.webp" alt="Hovering over spending categories, then opening Shopping and Travel to see each shop" width="100%">
</p>

## Everything at a glance

The overview shows your net worth with investments included, your total cash over any period you choose, each account, this month's spending and the next expected charges.

<p>
<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/overview-light.webp">
  <img src="docs/images/overview-dark.webp" alt="Overview with net worth split into cash, shares, INR and coins, and total cash over 90 days" width="100%">
</picture>
</p>

<table>
<tr>
<td width="50%" valign="top">

### Every payment, in one list

Search all your accounts together. Shops get their logo and a category, and correcting a category also updates matching payments on that account.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/transactions-light.webp">
  <img src="docs/images/transactions-dark.webp" alt="Transactions from two banks grouped by day" width="100%">
</picture>

</td>
<td width="50%" valign="top">

### Subscriptions, found for you

Momoni spots regular charges in your history and shows the price, the account and the next expected date.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/subscriptions-light.webp">
  <img src="docs/images/subscriptions-dark.webp" alt="Subscriptions with their next charge, account and monthly price" width="100%">
</picture>

</td>
</tr>
</table>

<sub>All screenshots use made-up accounts, payments and holdings. Dark and light mode follow your Mac, or choose one in Settings.</sub>

## Your investments

<p>
<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/investments-light.webp">
  <img src="docs/images/investments-dark.webp" alt="Investments with the total, its gain and each holding at Trade Republic and Binance" width="100%">
</picture>
</p>

Shares at Trade Republic come from the same export as its payments. Investments also tracks an OTP individual investment account (INR). Deposits come from your OTP payments, and your AI agent adds the rest from a screenshot. OTP shares no INR data with other apps, so its own statements stay the reference.

Prices come from [Lang & Schwarz](https://www.ls-tc.de), the exchange Trade Republic trades on. They are free, need no key and refresh every half hour while Momoni is open.

Coins at Binance show with their amount, price, value in EUR and gain since you bought them, from spot, Earn and staking. The key you add can only read, and Momoni refuses one that can trade, transfer or withdraw. [How it works](docs/guide.md#investments).

## Supported banks

Revolut and OTP banka connect through [Enable Banking](https://enablebanking.com), with payments from personal EUR accounts in Slovenia. Right after you approve a bank, Momoni asks for everything it shares, often a year or more. Later it adds new payments and keeps the old ones. Trade Republic comes from the transaction export in its app. Drop the CSV file on the Momoni window.

| | Bank | Balances | Transactions |
| :---: | --- | :---: | :---: |
| <img src="docs/images/revolut.svg" width="28" alt=""> | **Revolut** | ✓ | ✓ |
| <img src="docs/images/otp.svg" width="28" alt=""> | **OTP banka** | ✓ | ✓ |
| <img src="docs/images/trade-republic.svg" width="28" alt=""> | **Trade Republic** | ✓ | [From a CSV file](docs/setup.md#import-trade-republic) |

## iPhone app

Momoni also runs on iPhone, with the same pages laid out for a phone. Copy your accounts, history and bank access from your Mac by scanning a code, or connect your banks on the phone. The two do not sync after that. It is not in the App Store, and so far it has only run in the iOS Simulator. [Build it yourself](docs/setup.md#iphone-app).

## Quick start

Install Momoni with [Homebrew](https://brew.sh) on macOS 26 or later.

```sh
brew install perkzen/tap/momoni
momoni
```

Homebrew builds the app from source on your Mac, which takes a few minutes. The second command opens it.

To build it yourself, you need Apple's command-line tools and [Rust](https://rustup.rs).

```sh
git clone https://github.com/perkzen/momoni.git
cd momoni
./scripts/macos-app.sh
```

The script builds Momoni, signs it for your Mac and opens it.

To connect Revolut or OTP banka you need your own Enable Banking application and key. Trade Republic needs neither. The [setup guide](docs/setup.md) walks through it.

## Your data

<p>
<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/data-flow-light.svg">
  <img src="docs/images/data-flow-dark.svg" alt="Revolut, OTP banka, Binance and share prices reach Momoni on their own. You give Trade Republic exports and INR screenshots by hand, or through your AI agent. Everything is saved on your Mac." width="100%">
</picture>
</p>

Blue updates on its own while Momoni is open, after a one-time setup. Orange waits for you.

- **Read-only at banks and Binance.** Momoni asks for balances and transactions. It never requests payments or trades.
- **Local.** There is no Momoni server, account or analytics.
- **AI agents are your choice.** Claude, Codex and other AI agents can read your data, update the INR shown in Momoni and import a Trade Republic export only after you turn it on in Settings. They never change your real accounts. What they read goes to their provider.
- **Locked if you want.** Set a PIN in Settings and unlock with Touch ID.
- **Prices are your choice.** Momoni asks Lang & Schwarz for prices only after you turn it on. It sends the ISINs you hold, never how much. Coin prices come from Binance.
- **Yours to remove.** Disconnecting a bank deletes its session, balances and history from this Mac.
- **Not encrypted separately.** The local database is private to your macOS user, but it is a plain SQLite file, and the app lock does not encrypt it. Use FileVault to protect it.

More in the [privacy notice](privacy.md) and [terms of use](terms.md).

## Under the hood

| Package | What it does |
| --- | --- |
| [`apps/desktop`](apps/desktop) | The Mac app and its charts, drawn with GPUI |
| [`apps/mcp`](apps/mcp) | Access for AI agents over MCP |
| [`apps/ios`](apps/ios) | The iPhone app's screens, built with [Exact](https://github.com/expo/exact) |
| [`crates/mobile`](crates/mobile) | What each iPhone screen shows |
| [`crates/services`](crates/services) | Connecting, refreshing and totals |
| [`crates/integrations`](crates/integrations) | Bank connections and the Trade Republic import |
| [`crates/storage`](crates/storage) | SQLite and Keychain |
| [`crates/core`](crates/core) | Money, merchants, categories and subscriptions |

```sh
cargo test --workspace --locked
cargo fmt --all --check
```

The [architecture guide](docs/architecture.md) explains how it fits together and how to add a bank.

## Status

Momoni is a personal project and an early prototype.

## License

Momoni's code is available under the [MIT License](LICENSE). Bank and merchant logos are not covered by it.

<sub>Bank, merchant and agent logos belong to their owners and are used only to identify them. Sources: [Revolut](https://simpleicons.org/?q=revolut), [OTP banka](https://www.otpbanka.si/), [Trade Republic](https://traderepublic.com/favicon.ico), [Lang & Schwarz](https://www.ls-x.de/), [merchants](assets/merchants/README.md), [agents](assets/assistants/README.md).</sub>
