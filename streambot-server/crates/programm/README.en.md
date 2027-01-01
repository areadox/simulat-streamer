# Simulat-Streamer for Windows, Mac and Linux

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Simulat-Streamer as a program for Windows, Mac and Linux, for everyone without their own server. It is the same code as the [server](../../README.en.md), with the same overlays, actions and the same Stream Deck plugin. You do not need Docker. The program only runs while the PC is on.

## Installing

**Windows 10 and 11**

1. Download and run [simulat-streamer-setup.exe](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-setup.exe). Admin rights are not necessary.
2. Windows warns the first time because the installer is not signed: *More info → Run anyway*.

**Mac with macOS 12 or newer, Apple chip and Intel**

1. Download [simulat-streamer-mac.dmg](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-mac.dmg), open it and drag *Simulat-Streamer* into the *Applications* folder.
2. Start the program there. It is not registered with Apple, so macOS blocks the first start: click *Done*, not *Move to Trash*.
3. Open *System Settings → Privacy & Security*, click *Open Anyway* at the bottom and confirm with your Mac password. The button stays there for about an hour after the attempt. After that the program starts normally.

**Linux (x86_64, Ubuntu 22.04, Debian 12 or similarly recent)**

1. Download [simulat-streamer-linux.AppImage](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-linux.AppImage) and put it in a folder where it can stay.
2. Make the file executable and start it: `chmod +x simulat-streamer-linux.AppImage && ./simulat-streamer-linux.AppImage`. After that the program is also in the application menu.
3. GNOME only shows icons next to the clock with the [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/) extension, which Ubuntu includes. Without the icon, everything works through the web interface at `http://127.0.0.1:8091`, and `./simulat-streamer-linux.AppImage --beenden` quits the program.

**Then the same everywhere**

1. The web interface opens in the browser, and an icon appears next to the clock.
2. In the *Overview*, click *sign in* next to Twitch and enter the code at [twitch.tv/activate](https://www.twitch.tv/activate).
3. Connect OBS: address `127.0.0.1`, port `4455`, password from *OBS → Tools → WebSocket Server Settings*.

FFmpeg for the multistream is included.

## Using it

Double-clicking the icon next to the clock opens the web interface; on a Mac it is the first entry in the menu. The menu (right-click, on a Mac click) contains the folder with overlays and sounds, the log, *Start with Windows* (Mac and Linux: *Start at login*), *Reachable in the home network*, *Updates* and *Quit*.

- **Language:** On a German system everything is in German, otherwise in English. You can set this in `einstellungen.env` with `STREAMBOT_SPRACHE=de` or `en`; the web interface has *Sprache / Language* in the menu for this.
- **Access:** The program can only be reached on this PC and therefore needs no login. *Reachable in the home network* only works once a login password has been set under *Overview → My account*.
- **Updates:** The program checks every six hours and shows what is new. It is installed at the press of a button under *Users & update*, or by itself if *Automatic updates* is switched on there. Only stable versions are offered unless you choose *All, including pre-releases* there. If macOS asks whether Simulat-Streamer may manage apps, please allow it.
- **Authenticity:** Before every update the program checks a proof from GitHub that the release really comes from this project. If it is missing or does not match, nothing is installed, and the reason is shown under *Users & update*. To check a manual download, use the [GitHub CLI](https://cli.github.com): `gh attestation verify simulat-streamer-setup.exe --repo areadox/simulat-streamer --source-ref refs/heads/main`
- **Kick and Ko-fi:** Install [Tailscale](https://tailscale.com/download) on the PC and switch on the card *Address for Kick and Ko-fi* in the *Services* tab.
- **Streamer.bot on the same PC:** Both use port 8080. You can enter a different one in `einstellungen.env` (`STREAMBOT_WS_PORT`).

## Data

Everything is in one folder:

- Windows: `%LOCALAPPDATA%\Simulat-Streamer`
- Mac: `~/Library/Application Support/Simulat-Streamer`
- Linux: `~/.local/share/Simulat-Streamer`

It contains `data` (database and backups), `schluessel` (key), `dateien` (overlays and sounds), `protokoll` (log) and `einstellungen.env` (settings). For a new PC, quit the program and copy the whole folder. When uninstalling on Windows, you are asked whether the data should be removed too. On Mac and Linux, switch off the start at login, quit the program and delete it; delete the data folder by hand if you want to.

## Development

[`windows-programm.yaml`](../../../.github/workflows/windows-programm.yaml) builds the installer, tries it out with [`probe.ps1`](test/probe.ps1) and, whenever the file `VERSION` changes on `main`, publishes it as a [pre-release](https://github.com/areadox/simulat-streamer/releases/tag/vorabversion). [`mac-linux-programm.yaml`](../../../.github/workflows/mac-linux-programm.yaml) does the same for Mac and Linux with [`probe.sh`](test/probe.sh); the packages are made in [`paket`](paket). A pre-release becomes the stable version through [`stabil.yaml`](../../../.github/workflows/stabil.yaml) once its commit is in the file `STABIL`; only the finished files are copied. [`VERSION`](../../VERSION) contains the version number followed by the number of the pre-release. The built-in Twitch client ID is in the workflow. If you build your own edition, set the repo variable `TWITCH_CLIENT_ID` for this; if you only want to use your own Twitch application, enter it in `einstellungen.env`. `STREAMBOT_ORDNER=/tmp/test cargo run -p simulat-streamer` starts the program with its own data folder.
