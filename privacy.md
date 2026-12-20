# Momoni privacy notice

Momoni is a personal desktop prototype for its owner's use. It starts with an empty bank picker. Connecting an account is optional.

When the owner connects an account, Momoni uses a locally selected private key to sign requests to Enable Banking. The key stays on the device. Authentication takes place with the provider and bank. Momoni requests balance access for the maximum period advertised by the bank, with transaction access disabled. It uses the returned account identifier to retrieve and display a EUR balance. It does not initiate payments.

During approval Momoni can receive the browser redirect over HTTPS on the local loopback address. The local certificate and key stay on the device. Momoni checks the request state before exchanging the short-lived authorization code. Momoni reads the clipboard only when the owner chooses to paste the return URL. It clears the clipboard after validating that URL. Browser and clipboard history may retain copies. Keep the URL and key private.

Momoni holds connection details and the balance in memory. Clearing the connection locally or quitting drops that state. Neither action deletes the downloaded key or revokes bank consent. The app has no analytics or separate cloud database. Enable Banking and the bank process connection data under their own privacy notices.

The owner manages local data on the device. For questions about provider records or withdrawing access, contact Enable Banking or the bank through their official support channels.
