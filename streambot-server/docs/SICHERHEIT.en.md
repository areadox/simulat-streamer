# Security review: can the server run in a data centre?

[🇩🇪 Deutsch](SICHERHEIT.md) · 🇬🇧 English

As of 24 December 2026. The source code of the server, Docker setup and web interface was reviewed, plus a trial run in Docker. The yardstick was the usual recommendations for web applications (OWASP Top 10 and OWASP rules for storing passwords). This is not an independent penetration test and not a certification.

## Result

- **State before this review (`40b3486`): no.** It was built for a home network. On the internet, passwords would have been transmitted unencrypted and could have been tried out any number of times.
- **Now, installed with the location "Internet" (`./install.sh`): yes, for one streamer or people you trust.**
- **As a service for customers you do not know: no.** The users are not yet separated from each other strictly enough for that, see below.

## Found and fixed

| Problem | Risk | Solution | Applies |
|---|---|---|---|
| Web interface, overlays and WebSocket only via http/ws | high | Caddy with HTTPS and automatic certificate; the other ports are closed from outside | Internet |
| Passwords could be tried out without limit | high | Lock for 15 minutes after 10 different wrong passwords, failed attempts are in the log | always |
| WebSocket possible without a password: anyone could start actions | high | Every user gets a random WebSocket password, empty is not allowed | Internet |
| Multistream input without a password: anyone could stream on your channels | high | SRT password is generated and mandatory | Internet |
| Example password or no password at all possible | high | Server does not start with it, at least 12 characters | Internet |
| Third-party websites could trigger actions in the browser of a signed-in user (CSRF) | medium | Requests from third-party pages are rejected | always |
| Scripts and "fetch URL" reach internal addresses, e.g. the hosting provider's credentials (SSRF) | medium | Internal addresses blocked, also via detours such as redirects | Internet |
| Passwords stored with a fast method (SHA-256 in a loop) | medium | Argon2id; old hashes are replaced at the next login | always |
| Containers with more rights than necessary | medium | Almost all special rights removed | always |
| Security updates of the base system in the container did not arrive reliably | medium | `update` also fetches the base images | always |
| Databases with credentials for all accounts readable on the host | low | Now only readable for the service (root) | always |
| Two libraries with known vulnerabilities (SQLite, RSA) | low to medium | updated; a GitHub workflow (`streambot-audit.yaml`) now checks every week and on every change to the dependencies | always |
| Stream keys, tokens and passwords unencrypted in database and backups | medium | Encrypted (XChaCha20-Poly1305), key kept separately in `schluessel/`; existing data and backups are converted at start-up | always |
| Protective headers were missing (embedding in third-party pages) | low | added | always |
| After setup in a home network the WebSocket had no password: a foreign website in the browser could talk to it (2026-12-27) | high | New installations and new users get a random password. Existing users without one enter it themselves under *My account* | home network |
| Viewer text with `~name~` could print global variables (2026-12-27) | medium | Inserted text is not searched for placeholders again | always |
| The login lockout did not apply to many simultaneous attempts (2026-12-27) | medium | The lockout is checked again right before every attempt | always |
| Viewer text could trigger `@everyone` through Discord webhooks and alter JSON or addresses (2026-12-27) | low to medium | Values are escaped, `@everyone` only counts when the streamer writes it | always |

## Still open

1. **Users are not strictly separated.** Overlays of all users run under the same address as the web interface. A malicious user could upload an overlay that works with the admin's rights when the admin opens it. This would also give them access to the key for the credentials, because an admin may change passwords without the old one. The solution would be a second domain just for overlays.
2. **No two-factor sign-in.** The password is the only protection.
3. **The encryption of the credentials has limits.** It protects if only `data/`, a database or a backup falls into the wrong hands. Anyone who has root on the server or the whole disk (including a VM image) will also find the key there. Disk encryption at the hosting provider helps against this.
   - Actions, scripts, variables, points and quotes are not encrypted. So do not write tokens directly into scripts or variables. The values in `.env` are in plain text too.
   - Only an admin can download the key, after entering the password again, and the file is encrypted with its own password (Argon2id). On the home network, these passwords travel over http just like the login: anyone who can read the network traffic there could intercept them.
   - Copies and VM images from before the conversion still contain the credentials in plain text.
4. **Backups are only on the same server.** Copy the folder `data/` somewhere else regularly, and `schluessel/` once to a third place.
5. **Containers run as root**, though with heavily restricted rights.
6. **Programs without `wss`** cannot connect in internet operation, e.g. the giveaway tool. OBS overlays, the Stream Deck plugin and the dock work via https.
7. **The time library `chrono` is no longer maintained.** No vulnerability is known, but it should be replaced at some point.

## What you have to take care of yourself at the hosting provider

- Keep the operating system up to date (`unattended-upgrades`), SSH only with a key.
- In the provider's firewall, open only 80 and 443 (TCP), 9000 to 9009 (UDP, only for multistream) and SSH.
- Data protection: the server stores viewer names, points and watch times. With a hosting provider you usually need a data processing agreement (in Germany "AV-Vertrag"); this is easiest with a provider in the EU. This is a note, not legal advice.
