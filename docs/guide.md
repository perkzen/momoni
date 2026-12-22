# Using Momoni

[← Back to the README](../README.md)

- [Overview](#overview)
- [Transactions](#transactions)
- [Spending](#spending)
- [App lock](#app-lock)
- [AI assistants](#ai-assistants)
- [Keyboard](#keyboard)
- [How the numbers are worked out](#how-the-numbers-are-worked-out)

## Overview

Click the Momoni logo or press **⌘B** to expand or collapse the sidebar. Overview, Transactions and Spending are at the top, with Settings at the bottom. Settings groups bank integrations, security and assistants. [App lock](#app-lock) adds a PIN and Touch ID, and [AI assistants](#ai-assistants) lets Claude, Codex and others read your data. The first successful balance fetch opens Overview. Totals include each selected EUR cash account once. No investment holdings or manual entries are used.

Overview charts total cash over the last 30 or 90 days. The chart leaves earlier dates blank when the shared history starts later. Hover over the chart to read a day. Past days are estimates, worked back from the current balances through booked transactions. The chart is hidden when a visible account has no balance or no matching OTP or Revolut activity, or when there are fewer than 14 days of history. Below it are your accounts, this month's spending, expected subscription charges and the latest transactions. Click a category, charge or transaction to open it in Spending or Transactions.

## Transactions

Use Transactions to enable each bank separately, filter by account or month, and search by title, amount or category. Scroll to browse all matching saved transactions. Only nearby rows are rendered, and scrolling does not contact the bank. Select a row to change the category for matching names and payment direction on that account. Use the arrow keys and Enter or click a category. **Reset to automatic** removes the correction. Escape closes the picker without saving. Rules survive refreshes and are deleted when disconnecting that bank.

## Spending

Spending opens on **Flow**, a Sankey chart of booked EUR spending by category and merchant. Hover over a ribbon to highlight its path. Click a category, a merchant or a group such as **+3** to zoom into it. The payments behind the current view are listed below the chart. Use the path above the total, the back button or Escape to step out. Switch to **Daily** and click a bar to open that day. Select a payment to change its category in place, or choose **Open in Transactions** for the full list.

**People** collects payments to private persons and **Bank** collects payments and fees to a bank. Names decide this, so correct a mistake with a category. Choose Transfer for money that should not count as spending. Transfers between your own accounts show both banks, for example **Revolut → Trade Republic**.

**Subscriptions** lists services that charge a steady amount on a regular cycle, with the account, next expected date and any price change. Regular bills such as taxes are totaled separately. A known subscription service with a single charge appears under **Charged once so far**. Next dates are estimates from past charges.

## App lock

Turn on **App lock** in Settings and choose a 6-digit PIN. Momoni then locks when it opens, after 5 minutes without use and when you press **⌘L**. On a Mac with Touch ID you can also turn on **Touch ID**. The PIN keeps working.

After five wrong PINs in a row you wait 30 seconds before trying again, and longer after each further mistake. **Forgot PIN?** asks for Touch ID or your Mac password, then turns the lock off so you can choose a new PIN.

The lock hides Momoni from someone using your Mac. It does not encrypt the local database. Bank refreshes continue while Momoni is locked.

## AI assistants

Momoni includes a read-only [MCP](https://modelcontextprotocol.io) server, so an assistant can answer questions such as “What did I spend on groceries this month?”

1. Turn on **Assistant access** in Settings.
2. Click **Copy command** next to Claude Code or Codex and paste it into your terminal. This adds Momoni to that assistant.
3. Start a new session and ask.

For another assistant that runs local MCP servers, click **Copy path** and use it as the server command, without arguments. If you move Momoni, add it again.

The assistant can read visible accounts with their balances, transactions from Revolut and OTP banka, spending, subscriptions and cash history. It sees what Momoni last saved, even while Momoni is closed. It cannot refresh a bank, change anything or move money. Hidden accounts are left out, although a transfer to one can still name its bank.

**What an assistant reads leaves your Mac** and goes to its provider, such as Anthropic or OpenAI. The app lock does not stop an assistant. Turn off **Assistant access** to stop new questions right away. Use `claude mcp remove momoni` or `codex mcp remove momoni` to remove it from the assistant.

## Keyboard

**⌘B** shows or hides the sidebar, **⌘L** locks Momoni when a PIN is set and **⌘Q** quits.

On Spending and Transactions, Tab moves between filters. Enter or Space opens the focused menu, the arrow keys move through the options, and Home and End jump to the first and last choices. Enter selects and Escape closes the menu. Keyboard selection is immediate. The charts and menus respect the macOS Reduce Motion setting at launch.

## How the numbers are worked out

The first and current months in the rolling 90-day window may be partial. The current month compares spending through today with the same period last month when available. Identified transfers are excluded and refunds are shown separately. Net cash flow equals income, refunds and money from people minus spending. Savings rate divides net cash flow by income. Money received from people is shown separately from income. Transfers are detected when the counterparty IBAN matches an imported account, or when the payee has the same name as the holder of your linked accounts. Trade Republic is identified by its German bank code. Missing identifiers, transfers to unlinked accounts and unlabeled refunds may require manual corrections.
