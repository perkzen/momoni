# Using Momoni

[← Back to the README](../README.md)

- [Overview](#overview)
- [Transactions](#transactions)
- [Spending](#spending)
- [Investments](#investments)
- [App lock](#app-lock)
- [AI agents](#ai-agents)
- [Keyboard](#keyboard)
- [How the numbers are worked out](#how-the-numbers-are-worked-out)

## Overview

Click the Momoni logo or press **⌘B** to expand or collapse the sidebar. Overview, Transactions, Spending and Investments are at the top, with Settings at the bottom. **Refresh**, just above Settings, or **⌘R** on any page asks your banks, Binance and the price service for what is new. A message then says if one of them did not answer. Point at it to see when everything was last updated. It appears once there is something to refresh. A bank whose access has ended needs **Renew access** first, and Trade Republic needs a new export. Settings is a short list of sections: **Integrations**, **Appearance**, **Security**, **iPhone** and **AI agents**. An amber dot marks one that needs a look. Click a section to open it. The arrow or **Esc** goes back. **Appearance** follows your Mac until you choose **Light** or **Dark**. It also sets the background of every page: plain, or one of seven patterns. **Glass**, under **Cards**, lets the pattern show softly through the cards and menus. [App lock](#app-lock) adds a PIN and Touch ID, **iPhone** [copies everything to your phone](setup.md#copy-everything-from-your-mac), and [AI agents](#ai-agents) lets Claude, Codex and others read your data. The first successful balance fetch or import opens Overview. Totals include each selected EUR cash account once. Investments count toward net worth and never toward total cash.

With investments, Overview opens with your net worth: total cash, Trade Republic shares, the OTP INR and Binance added together. Point at the bar or an amount to match them up. Investments use their last known prices. Net worth is unavailable until every visible account has a balance and Binance, if connected, has sent its first values.

Overview charts total cash over the last 30 days (**1M**), 90 days (**3M**), a year (**1Y**) or **All** known days. The last two appear once enough days are known. For your own dates, click the calendar next to them and choose the first and the last day. Click the name of the month to jump to another one. When your dates end before today, the amount above the chart is from their last day. There is no line for net worth, because Momoni does not keep past prices. The chart leaves earlier dates blank when the shared history starts later. Hover over the chart to read a day. Past days are estimates, worked back from the current balances through booked transactions. The chart is hidden when a visible account has no balance or no matching activity, or when there are fewer than 14 days of history. Below it are your accounts, this month's spending, expected subscription charges and the latest transactions. Click a category, charge or transaction to open it in Spending or Transactions.

## Transactions

Use Transactions to enable OTP and Revolut separately, filter by account, by month or by your own days with **Custom range**, and search by title, amount or category. **⌘F** opens the search from any page, and **Esc** clears it. Scroll to browse all matching saved transactions. Only nearby rows are rendered, and scrolling does not contact the bank. Select a row to change the category for matching names and payment direction on that account. Use the arrow keys and Enter or click a category. **Reset to automatic** removes the correction. Escape closes the picker without saving. Rules survive refreshes and are deleted when disconnecting that bank.

## Spending

Spending starts with the net cash flow of the month. The upper bar is money in, the lower bar is money out and what is left, and the ring shows your savings rate. Hover over a part to match it with its amount.

Below it, **Flow** is a Sankey chart of EUR spending, pending payments included, by category and merchant. The smallest categories share one ribbon that splits into categories, not merchants. Hover over a ribbon to highlight its path. Click a category, a merchant or a group such as **+3** to zoom into it. The payments behind the current view are listed below the chart. Use the path above the total, the back button or Escape to step out. Switch to **Daily** to see each day, split by category. Point at a bar for the amounts, or click it to open that day. Select a payment to change its category in place, or choose **Open in Transactions** for the full list.

**People** collects payments to private persons and **Bank** collects payments and fees to a bank. Names decide this, so correct a mistake with a category. Choose Transfer for money that should not count as spending. Transfers between your own accounts show both banks, for example **Revolut → Trade Republic**.

**Subscriptions** lists services that charge a steady amount on a regular cycle, with the account, next expected date and any price change. Regular bills such as taxes are totaled separately. A known subscription service with a single charge appears under **Charged once so far**. Next dates are estimates from past charges.

## Investments

Investments shows three things apart: the shares in your Trade Republic export, one OTP individual investment account (INR), and your coins at Binance. The card at the top adds them together. Its ring has one arc for each holding or coin: point at an arc or a row to see its amount and share. Every percentage is a share of all investments, so the rows of an account add up to the percentage next to its name. Money going in and out is in Transactions.

### Trade Republic shares

[Import the transaction export](setup.md#import-trade-republic) and your shares appear, with their number, value and gain. There is nothing to type in. Import a newer export after you buy or sell.

The export has no current prices. Until you turn on [automatic prices](#prices), Momoni uses your last trade. The cost includes purchase fees. If the export has a change that does not say how many shares you gained or lost, such as a split, Momoni asks you to check that holding in the Trade Republic app.

The shares count toward net worth on Overview and never toward total cash. **Remove** in the Trade Republic **•••** menu deletes them with the payments and their saved prices.

### OTP INR

Momoni follows one INR. OTP does not share its cash or holdings with other apps, so an [AI agent](#ai-agents) reads them from a screenshot.

1. On Investments, click **Start tracking** for OTP INR. Momoni adds the payments between your connected accounts and the account OTP publishes for INR deposits. New ones are added after each refresh or import.
2. Turn on [agent access](#ai-agents), share a screenshot of your INR in OTP and ask your agent to update your INR in Momoni.
3. Share a new screenshot after you buy or sell, or when the cash is different. If you made a deposit, refresh OTP in Momoni first.

Momoni compares the units and cash with what it has and saves only the difference, so the same screenshot twice changes nothing. Dividends, fees and small differences are saved as a correction.

To take out a wrong trade, deposit or correction, or to delete the whole INR, ask the agent too. Momoni has no buttons for changing the INR. A change appears when you return to the Momoni window.

### Binance

Binance shows what each of your coins is worth now. Momoni can only read. It has no code that trades, transfers or withdraws.

1. Open **Settings → Integrations**, click **Connect** next to Binance, then **Open Binance**.
2. In Binance, create an API key and choose **System generated**. Leave **Enable Reading** as the only permission. A key that can only read does not need an IP restriction.
3. Click **Paste key…** and paste both parts. Binance shows the secret key only once.

Momoni asks Binance what the key may do before it reads anything, and again at every refresh. It refuses a key that can trade, transfer or withdraw and says which permission to turn off. The key is saved only in Keychain.

**What is counted.** Each coin adds up your spot wallet, flexible and locked Simple Earn, and on-chain staking. Binance also puts receipts for flexible Earn in the spot wallet. Momoni leaves those out, so the same coins are not counted twice. Staked coins that Binance pays out as a coin of their own, such as WBETH, count as that coin. The Funding wallet, margin, futures and other products are not included. If Binance refuses to share one kind of Earn, the rest still shows, and a note says what is missing.

**Prices** are Binance's own last prices. A coin without a EUR pair is converted through another pair, such as USDT. Coins worth less than a cent, or that Binance has no current price for, are not shown or counted. Amounts keep all their decimals.

**Gain** compares the value of a coin with what you paid for it, like the gain of your shares. Momoni reads your purchases, trades, conversions, rewards, deposits and withdrawals at Binance to work that out. The first time takes a few minutes, and the gain appears when all of it is read. The cost is an average that includes fees. Rewards and interest cost nothing. A payment in another currency or coin counts at its EUR price in that minute, with US dollars counted as USDT.

A coin shows a gain only when what you got at Binance explains at least 95% of what you hold. Coins you sent from another wallet have no known cost, so Momoni leaves the gain out instead of guessing. The total at the top of Investments then says **without some coins**, or **without Binance** when no coin has a known cost.

Momoni refreshes Binance when it opens, about every 30 minutes while it is open and when you choose **Refresh** in the **•••** menu. If that fails, the last values stay and Momoni shows when they are from. When Binance asks for a pause, the row says **Paused** and until when. Momoni does not ask again before that.

**Disconnect** in the **•••** menu removes the key and the saved coins, prices and purchases from this Mac after you confirm. The key itself stays at Binance until you delete it there in API Management.

### Prices

Trade Republic and the INR use the same prices. Coins use Binance's own. Open **Settings → Integrations** and turn on **Lang & Schwarz** under **Prices**. They come from [Lang & Schwarz](https://www.ls-tc.de), the exchange Trade Republic trades on, in EUR. They are free and need no key. Momoni sends only the ISINs you hold, never units or amounts.

Momoni asks when it opens, every half hour while it is open and when you click **Refresh**. A price is the middle between what buyers and sellers offer, so it can differ by a little from the one in your bank's app. When the exchange is closed, the last price stays.

Each account shows when its newest price is from: the time for today, the day for an older one. Until a price is known, Momoni uses your last trade. If Lang & Schwarz does not have an investment of your INR, your agent can save its price from a screenshot.

The prices are for private use. Lang & Schwarz does not document this service for other apps, so it can change or stop. Momoni then keeps the last known prices and says so in Settings.

### Value and gain

For the INR, **Value** is holdings at their last known price plus uninvested cash. **Gain** is that value minus what you paid in. The gain of a holding compares its value with the average cost, including purchase fees. Taxes and costs of selling are not included.

INR payments count as transfers, not as spending or income, unless you chose a category for that name. The account they go to is matched by its number. If OTP uses the same number for other investment accounts, ask an agent to remove the wrong ones. They do not come back.

Disconnecting OTP keeps your INR. Deleting it through an agent keeps imported shares and Binance. AI agents can read all of your investments, but the INR is the only one they can edit.

## App lock

Turn on **App lock** in Settings → Security and choose a 4-digit PIN. Momoni then locks when it opens, after 5 minutes without use and when you press **⌘L**. On a Mac with Touch ID you can also turn on **Touch ID**. The PIN keeps working.

After five wrong PINs in a row you wait 30 seconds before trying again, and longer after each further mistake. **Forgot PIN?** asks for Touch ID or your Mac password, then turns the lock off so you can choose a new PIN.

The lock hides Momoni from someone using your Mac. It does not encrypt the local database. Bank refreshes continue while Momoni is locked.

## AI agents

Momoni includes an [MCP](https://modelcontextprotocol.io) server, so an agent can answer questions such as “What did I spend on groceries this month?”, update the INR shown in Momoni from a screenshot and import a Trade Republic export.

1. Turn on **Agent access** in Settings → AI agents.
2. Click **Copy prompt** and paste it into your agent, such as Claude Code, Codex or Antigravity. It adds Momoni to its own MCP servers.
3. Start a new session and ask.

To add it by hand, use the path in that prompt as the server command, without arguments. If you move Momoni, copy the prompt again.

The agent can read visible accounts with their balances, their transactions, spending, subscriptions, cash history and net worth. It can also read your investments: Trade Republic shares and trades, the OTP INR, and your coins at Binance with how they were bought. It never sees your Binance key. It sees what Momoni last saved, even while Momoni is closed. It can change two things, and only in Momoni: the INR, never your account at OTP, and your Trade Republic payments and shares, by importing an export. It cannot refresh a bank, trade or move money. Hidden accounts are left out, although a transfer to one can still name its bank.

To import a Trade Republic export, give your agent the file or its path on this Mac and ask it to import it into Momoni. The agent only needs the path, and Momoni reads the file itself. What is in the export stays on your Mac unless the agent opens the file or you attach it to a chat. New payments appear when you return to the Momoni window.

**What an agent reads leaves your Mac** and goes to its provider, such as Anthropic or OpenAI. The app lock does not stop an agent. Let your agent ask you before it removes or deletes something. Turn off **Agent access** to stop new questions and changes right away. To remove Momoni from an agent, ask it to or delete `momoni` from its MCP servers.

## Keyboard

**⌘B** shows or hides the sidebar, **⌘F** searches transactions, **⌘L** locks Momoni when a PIN is set and **⌘Q** quits.

On Spending and Transactions, Tab moves between filters. Enter or Space opens the focused menu, the arrow keys move through the options, and Home and End jump to the first and last choices. Enter selects and Escape closes the menu. In a calendar the arrow keys move by day and week, and Page Up and Page Down by month. Pages, menus and dialogs move briefly when you use the mouse, and change at once when you use the keyboard. If Reduce Motion is on in macOS when Momoni starts, these animations are off.

## How the numbers are worked out

Every month with a payment is in the month menu. The arrows beside it on Spending go to the month before and after. Payments stay in Momoni after the bank stops sharing them. The first month and the current one may be partial. If Momoni did not read a bank for more than 90 days, the days in between can be missing. Renewing access can bring them back. An imported Trade Republic account keeps its whole history, and its balance is the sum of its payments. The current month compares spending through today with the same period last month, if all shown accounts go back that far. Subscriptions come from the last 90 days. Refunds are shown separately. Pending payments count as spending right away, although the bank can still change or cancel them. Pending money in counts once booked.

The **Personal transfers** total includes money received from other people, such as a friend paying you back. Net cash flow equals income, refunds and personal transfers minus spending. Savings rate divides net cash flow by income.

Momoni excludes transfers between your own accounts from cash flow. It identifies them when the counterparty IBAN matches an imported account, or when the payee has the same name as the holder of your linked accounts. Trade Republic is identified by its German bank code. Missing identifiers, transfers to unlinked accounts and unlabeled refunds may require manual corrections.
