# Sicherheitsprüfung: Kann der Server im Rechenzentrum laufen?

Stand: 24.12.2026. Geprüft wurde der Quelltext von Server, Docker-Aufbau und Weboberfläche, dazu ein Probelauf in Docker. Maßstab waren die üblichen Empfehlungen für Webanwendungen (OWASP Top 10 und OWASP-Regeln zum Speichern von Passwörtern). Das ist kein unabhängiger Penetrationstest und keine Zertifizierung.

## Ergebnis

- **Stand vor dieser Prüfung (`40b3486`): nein.** Er war für ein Heimnetz gebaut. Im Internet wären Passwörter unverschlüsselt übertragen worden und beliebig oft ausprobierbar gewesen.
- **Jetzt, mit Standort „Internet“ installiert (`./install.sh`): ja, für einen Streamer oder Leute, denen du vertraust.**
- **Als Angebot für fremde Kunden: nein.** Dafür sind die Benutzer untereinander noch nicht streng genug getrennt, siehe unten.

## Gefunden und behoben

| Problem | Risiko | Lösung | Gilt |
|---|---|---|---|
| Weboberfläche, Overlays und WebSocket nur über http/ws | hoch | Caddy mit HTTPS und automatischem Zertifikat; die anderen Ports sind von außen zu | Internet |
| Passwörter unbegrenzt ausprobierbar | hoch | Sperre für 15 Minuten nach 10 verschiedenen falschen Passwörtern, Fehlversuche stehen im Log | immer |
| WebSocket ohne Passwort möglich: Jeder könnte Actions starten | hoch | Jeder Benutzer bekommt ein zufälliges WebSocket-Passwort, leer ist nicht erlaubt | Internet |
| Multistream-Eingang ohne Passwort: Jeder könnte auf deinen Kanälen senden | hoch | SRT-Passwort wird erzeugt und ist Pflicht | Internet |
| Beispiel-Passwort oder gar kein Passwort möglich | hoch | Server startet damit nicht, mindestens 12 Zeichen | Internet |
| Fremde Webseiten konnten im Browser eines angemeldeten Benutzers Aktionen auslösen (CSRF) | mittel | Anfragen von fremden Seiten werden abgelehnt | immer |
| Skripte und „URL abrufen“ erreichen interne Adressen, z. B. Zugangsdaten des Hosters (SSRF) | mittel | Interne Adressen gesperrt, auch über Umwege wie Weiterleitungen | Internet |
| Passwörter mit schnellem Verfahren gespeichert (SHA-256 in Schleife) | mittel | Argon2id; alte Hashes werden beim nächsten Login ersetzt | immer |
| Container mit mehr Rechten als nötig | mittel | Fast alle Sonderrechte entzogen | immer |
| Sicherheitsupdates des Grundsystems im Container kamen nicht sicher an | mittel | `update` holt die Grundimages mit | immer |
| Datenbanken mit Zugängen für alle Konten auf dem Host lesbar | niedrig | Nur noch für den Dienst (root) lesbar | immer |
| Zwei Bibliotheken mit bekannten Lücken (SQLite, RSA) | niedrig bis mittel | aktualisiert; ein GitHub-Workflow (`streambot-audit.yaml`) prüft jetzt jede Woche und bei jeder Änderung der Abhängigkeiten | immer |
| Schutz-Kopfzeilen fehlten (Einbetten in fremde Seiten) | niedrig | ergänzt | immer |

## Noch offen

1. **Benutzer sind nicht streng getrennt.** Overlays aller Benutzer laufen unter derselben Adresse wie die Weboberfläche. Ein böswilliger Benutzer könnte ein Overlay hochladen, das beim Öffnen durch den Admin mit dessen Rechten arbeitet. Lösung wäre eine zweite Domain nur für Overlays.
2. **Keine Zwei-Faktor-Anmeldung.** Es schützt allein das Passwort.
3. **Zugänge liegen unverschlüsselt in der Datenbank** (Twitch-Tokens, OBS-Passwort, Stream-Keys). Wer root auf dem Server hat oder an die Festplatte kommt, kann sie lesen. Beim Hoster möglichst Festplattenverschlüsselung nutzen.
4. **Sicherungen liegen nur auf demselben Server.** Den Ordner `data/` regelmäßig woanders hin kopieren.
5. **Container laufen als root**, wenn auch mit stark beschnittenen Rechten.
6. **Programme ohne `wss`** können sich im Internetbetrieb nicht verbinden, z. B. das Giveaway-Tool. OBS-Overlays, das Stream-Deck-Plugin und das Dock funktionieren über https.
7. **Die Zeit-Bibliothek `chrono` wird nicht mehr gepflegt.** Eine Lücke ist nicht bekannt, sie sollte aber irgendwann ersetzt werden.

## Was du beim Hoster selbst erledigen musst

- Betriebssystem aktuell halten (`unattended-upgrades`), SSH nur mit Schlüssel.
- In der Firewall des Hosters nur 80 und 443 (TCP), 9000 bis 9009 (UDP, nur für Multistream) und SSH öffnen.
- Datenschutz: Der Server speichert Zuschauernamen, Punkte und Sehzeiten. Bei einem Hoster brauchst du in der Regel einen Vertrag zur Auftragsverarbeitung (AV-Vertrag), am einfachsten bei einem Anbieter in der EU. Das ist ein Hinweis, keine Rechtsberatung.
