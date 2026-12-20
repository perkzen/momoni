# Momoni privacy notice

Momoni is a personal desktop prototype for its owner's use. It starts with an empty bank picker. Connecting an account is optional.

When the owner connects an account through Enable Banking, Momoni uses a locally selected private key to sign requests to Enable Banking. The key stays on the device. Authentication takes place with the provider and bank. Momoni requests balance access for the maximum period advertised by the bank, with transaction access disabled. It retrieves the selected EUR balances after approval, once on each app launch, and when the owner refreshes a bank. It does not initiate payments.

The optional unofficial Trade Republic connector sends a phone number and PIN directly to Trade Republic for login. Momoni does not save the PIN or phone number. It stores session cookies and a device identifier in Keychain. The session may grant broader access than the data Momoni reads. The connector requests cash balances and recent activity on connection, startup, manual refresh and every 30 minutes while open. Selected EUR activity, including event IDs, titles, timestamps, types, settlement flags and amounts, is saved locally in the same unencrypted database as balances. Disconnect removes this local activity and the saved session.

During Enable Banking approval Momoni can receive the browser redirect over HTTPS on the local loopback address. The local certificate and key stay on the device. Momoni checks the request state before exchanging the short-lived authorization code. Momoni reads the clipboard only when the owner chooses to paste the return URL. It clears the clipboard after validating that URL. Browser and clipboard history may retain copies. Keep the URL and key private.

Momoni saves selected account and session identifiers, the consent expiry and the signing key path in macOS Keychain. Masked account labels, balance history and observation times are stored in a local SQLite database in the user’s Application Support folder. This database is not separately encrypted. Quitting preserves these records. Disconnect removes that bank’s session and history from Momoni on this Mac. It does not remove copies in backups, delete the downloaded key or revoke bank consent. The app has no analytics or separate cloud database. Enable Banking and the bank process connection data under their own privacy notices.

The owner manages local data on the device. For questions about provider records or withdrawing access, contact Enable Banking or the bank through their official support channels.
