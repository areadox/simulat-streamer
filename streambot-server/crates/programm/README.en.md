# Simulat-Streamer for Windows

[🇩🇪 Deutsch](README.md) · 🇬🇧 English

Simulat-Streamer as a program for Windows 10 and 11, for everyone without their own server. It is the same code as the [server](../../README.en.md), with the same overlays, actions and the same Stream Deck plugin. You do not need Docker. The program only runs while the PC is on.

## Installing

1. Download and run [simulat-streamer-setup.exe](https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-setup.exe). Admin rights are not necessary.
2. Windows warns the first time because the installer is not signed: *More info → Run anyway*.
3. The web interface then opens in the browser, and an icon appears next to the clock.
4. In the *Overview*, click *sign in* next to Twitch and enter the code at [twitch.tv/activate](https://www.twitch.tv/activate).
5. Connect OBS: address `127.0.0.1`, port `4455`, password from *OBS → Tools → WebSocket Server Settings*.

FFmpeg for the multistream is included.

## Using it

Double-clicking the icon next to the clock opens the web interface. The menu (right-click) contains the folder with overlays and sounds, the log, *Start with Windows*, *Reachable in the home network*, *Updates* and *Quit*.

- **Language:** On a German Windows everything is in German, otherwise in English. You can set this in `einstellungen.env` with `STREAMBOT_SPRACHE=de` or `en`; the web interface has *Sprache / Language* in the menu for this.
- **Access:** The program can only be reached on this PC and therefore needs no login. *Reachable in the home network* only works once a login password has been set under *Overview → My account*.
- **Updates:** The program checks twice a day and shows what is new. It is only installed at the press of a button, under *Users & update*.
- **Kick and Ko-fi:** Install [Tailscale](https://tailscale.com/download/windows) on the PC and switch on the card *Address for Kick and Ko-fi* in the *Services* tab.
- **Streamer.bot on the same PC:** Both use port 8080. You can enter a different one in `einstellungen.env` (`STREAMBOT_WS_PORT`).

## Data

Everything is in `%LOCALAPPDATA%\Simulat-Streamer`: `data` (database and backups), `schluessel` (key), `dateien` (overlays and sounds), `protokoll` (log) and `einstellungen.env` (settings). For a new PC, quit the program and copy the whole folder. When uninstalling, you are asked whether the data should be removed too.

## Development

[`windows-programm.yaml`](../../../.github/workflows/windows-programm.yaml) builds the installer, tries it out with [`probe.ps1`](test/probe.ps1) and publishes it from `main`. The built-in Twitch client ID is in the workflow. If you build your own edition, set the repo variable `TWITCH_CLIENT_ID` for this; if you only want to use your own Twitch application, enter it in `einstellungen.env`. Under Linux, `STREAMBOT_ORDNER=/tmp/test cargo run -p simulat-streamer` starts the same thing without the icon.
