# Security review: can the server run in a data centre?

[🇩🇪 Deutsch](SICHERHEIT.md) · 🇬🇧 English

As of 24 December 2026. The source code of the server, Docker setup and web interface was reviewed, plus a trial run in Docker. The yardstick was the usual recommendations for web applications (OWASP Top 10 and OWASP rules for storing passwords). This is not an independent penetration test and not a certification.

## Result

- **State before this review (`40b3486`): no.** It was built for a home network. On the internet, passwords would have been transmitted unencrypted and could have been tried out any number of times.
- **Now, installed with the location "Internet" (`./install.sh`): yes, for one streamer or people you trust.**
- **As a service for outside customers: no.** The users are separated from each other but share one program and its performance, see below.

## Found and fixed

| Problem | Risk | Solution | Applies |
|---|---|---|---|
| Web interface, overlays and WebSocket only via http/ws | high | Caddy with HTTPS and automatic certificate; the other ports are closed from outside | Internet |
| Passwords could be tried out without limit | high | Lock for 15 minutes after 10 different wrong passwords, failed attempts are in the log | always |
| WebSocket possible without a password: anyone could start actions | high | Every user gets a random WebSocket password, empty is not allowed | Internet |
| Multistream input without a password: anyone could stream on your channels | high | SRT password is generated and mandatory | Internet |
| Picture and sound from the OBS plugin reached the server unencrypted on the home network, and anyone on the network could send there (28 Dec 2026) | medium | The server creates the SRT password by itself and sends it to the plugin; the input then only accepts encrypted streams. OBS can also send encrypted without the plugin | Home network |
| Example password or no password at all possible | high | Server does not start with it, at least 12 characters | Internet |
| Third-party websites could trigger actions in the browser of a signed-in user (CSRF) | medium | Requests from third-party pages are rejected | always |
| Scripts and "fetch URL" reach internal addresses, e.g. the hosting provider's credentials (SSRF) | medium | Internal addresses blocked, also via detours such as redirects | Internet |
| Passwords stored with a fast method (SHA-256 in a loop) | medium | Argon2id; old hashes are replaced at the next login | always |
| Containers with more rights than necessary | medium | Almost all special rights removed | always |
| Security updates of the base system in the container did not arrive reliably | medium | `update` also fetches the base images | always |
| A swapped download in the release would have been installed as an update of the program (28 December 2026) | medium | The program now only installs releases with a proof of authenticity from GitHub (artifact attestation). It proves repository, branch and workflow, not that the code itself is harmless | Program |
| Databases with credentials for all accounts readable on the host | low | Now only readable for the service (root) | always |
| Two libraries with known vulnerabilities (SQLite, RSA) | low to medium | updated; a GitHub workflow (`streambot-audit.yaml`) now checks every week and on every change to the dependencies | always |
| Stream keys, tokens and passwords unencrypted in database and backups | medium | Encrypted (XChaCha20-Poly1305), key kept separately in `schluessel/`; existing data and backups are converted at start-up | always |
| Protective headers were missing (embedding in third-party pages) | low | added | always |
| After setup in a home network the WebSocket had no password: a foreign website in the browser could talk to it (2026-12-27) | high | New installations and new users get a random password. Existing users without one enter it themselves under *My account* | home network |
| Viewer text with `~name~` could print global variables (2026-12-27) | medium | Inserted text is not searched for placeholders again | always |
| The login lockout did not apply to many simultaneous attempts (2026-12-27) | medium | The lockout is checked again right before every attempt | always |
| Viewer text could trigger `@everyone` through Discord webhooks and alter JSON or addresses (2026-12-27) | low to medium | Values are escaped, `@everyone` only counts when the streamer writes it | always |
| The update service wrote as root into a folder the container also writes to (2026-12-27) | low | It now writes to `stand/`, which is read-only for the container | always |
| Roles given through the Discord bot could go to the wrong person with similar names (2026-12-27) | low | Only exact matches count | always |
| Overlays ran under the same address as the web interface: another user's overlay could misuse its sign-in (2026-12-28) | high | Overlays run on the WebSocket port, a different origin for the browser. Old addresses are redirected | home network |
| Whoever uses the main folder also had the folders of the other users in it (2026-12-28) | medium | Folders of other users are blocked for file access and overlay addresses | always |
| Scripts of every user reached devices in the home network (2026-12-28) | medium | Blocked without admin rights, the admin can allow it per user | always |
| A new user with the name of a deleted one got their data, and open connections of a deleted user stayed open (2026-12-28) | medium | Old data is set aside, connections are closed on deletion | always |
| One user could take up the multistream port, disk or memory for everyone (2026-12-28) | low | Ports are assigned only once; without admin rights at most 5 GB of files and 16 scripts at a time | always |
| Scripts and actions, including imported ones, could read the stream key for the OBS input, the SRT password, Discord webhooks and, through OBS, its stream key, or have stored stream keys sent to another address (2026-12-28) | high | Functions for credentials and connections only work in the web interface (`sb-core/src/rechte.rs`) | always |
| An uploaded overlay from strangers received the WebSocket password and with it all rights (2026-12-28) | high | Newly uploaded overlays get their own address, may only read and run isolated in the browser until the streamer approves them | with WebSocket password |

## Still open

1. **Users share one server.** Each user only reaches their own data, but it is still one program for everyone:
   - In internet operation, overlays and web interface run under the same address by default, because only port 443 is open to the outside. If people you do not trust use it there, add `COMPOSE_FILE=docker-compose.yml:docker-compose.overlays.yml` to `.env`, open port 8443 (TCP) and run `update --immer`.
   - The overlays of different users share one address among themselves. They do not store credentials there.
   - Every user can set up a connection to any OBS. So protect OBS on every PC with a password.
   - Computing time and bandwidth are not limited per user. Admins may do everything.
2. **Two-factor sign-in is optional.** Everyone switches it on for themselves under *Overview → Two-factor sign-in*. It protects the web interface. The WebSocket for overlays has its own password, and the app password for the Stream Deck may start actions and call functions, but cannot change users, files or the sign-in.
3. **The encryption of the credentials has limits.** It protects if only `data/`, a database or a backup falls into the wrong hands. Anyone who has root on the server or the whole disk (including a VM image) will also find the key there. Disk encryption at the hosting provider helps against this.
   - Actions, scripts, variables, points and quotes are not encrypted. So do not write tokens directly into scripts or variables. The values in `.env` are in plain text too.
   - Only an admin can download the key, after entering the password again, and the file is encrypted with its own password (Argon2id). On the home network, these passwords travel over http just like the login: anyone who can read the network traffic there could intercept them.
   - Copies and VM images from before the conversion still contain the credentials in plain text.
4. **By default, backups are only on the same server.** A second location (Nextcloud with its own app password, or WebDAV, e.g. a NAS) can be set under *Overview → Daily backups*. It receives the database of each user who switches this on. Overlays, sounds and the user list are not included, so copy `data/` and `overlay-server/overlays/` regularly. Copy `schluessel/` once to a third place.
5. **Containers run as root**, though with heavily restricted rights.
6. **Programs without `wss`** cannot connect in internet operation, e.g. the giveaway tool. OBS overlays, the Stream Deck plugin and the dock work via https.
7. **Approved overlays and scripts may do a lot.** Newly uploaded overlays may only display, but this only works with a WebSocket password. Approved ones, bundled ones and those uploaded before this change receive it and can use it to start actions, write to chat and read variables. Restricted ones also see the chat and may fetch addresses on the internet. Scripts may chat, ban, control OBS and change files in the user's own folder, and read overlay addresses of other services stored there.
8. **The time library `chrono` is no longer maintained.** No vulnerability is known, but it should be replaced at some point.

## What you have to take care of yourself at the hosting provider

- Keep the operating system up to date (`unattended-upgrades`), SSH only with a key.
- In the provider's firewall, open only 80 and 443 (TCP), 9000 to 9009 (UDP, only for multistream) and SSH.
- Data protection: the server stores viewer names, points and watch times. With a hosting provider you usually need a data processing agreement (in Germany "AV-Vertrag"); this is easiest with a provider in the EU. This is a note, not legal advice.
