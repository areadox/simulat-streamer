# Sicherheitsprüfung: Kann der Server im Rechenzentrum laufen?

🇩🇪 Deutsch · [🇬🇧 English](SICHERHEIT.en.md)

Stand: 24.12.2026. Geprüft wurde der Quelltext von Server, Docker-Aufbau und Weboberfläche, dazu ein Probelauf in Docker. Maßstab waren die üblichen Empfehlungen für Webanwendungen (OWASP Top 10 und OWASP-Regeln zum Speichern von Passwörtern). Das ist kein unabhängiger Penetrationstest und keine Zertifizierung.

## Ergebnis

- **Stand vor dieser Prüfung (`40b3486`): nein.** Er war für ein Heimnetz gebaut. Im Internet wären Passwörter unverschlüsselt übertragen worden und beliebig oft ausprobierbar gewesen.
- **Jetzt, mit Standort „Internet“ installiert (`./install.sh`): ja, für einen Streamer oder Leute, denen du vertraust.**
- **Als Angebot für fremde Kunden: nein.** Die Benutzer sind voneinander getrennt, teilen sich aber ein Programm und seine Leistung, siehe unten.

## Gefunden und behoben

| Problem | Risiko | Lösung | Gilt |
|---|---|---|---|
| Weboberfläche, Overlays und WebSocket nur über http/ws | hoch | Caddy mit HTTPS und automatischem Zertifikat; die anderen Ports sind von außen zu | Internet |
| Passwörter unbegrenzt ausprobierbar | hoch | Sperre für 15 Minuten nach 10 verschiedenen falschen Passwörtern, Fehlversuche stehen im Log | immer |
| WebSocket ohne Passwort möglich: Jeder könnte Actions starten | hoch | Jeder Benutzer bekommt ein zufälliges WebSocket-Passwort, leer ist nicht erlaubt | Internet |
| Multistream-Eingang ohne Passwort: Jeder könnte auf deinen Kanälen senden | hoch | SRT-Passwort wird erzeugt und ist Pflicht | Internet |
| Bild und Ton vom OBS-Plugin gingen im Heimnetz unverschlüsselt zum Server, und jeder im Netz konnte dorthin senden (28.12.2026) | mittel | Der Server erzeugt das SRT-Passwort von selbst und schickt es dem Plugin, der Eingang nimmt dann nur noch verschlüsselte Streams an. Auch ohne Plugin kann OBS verschlüsselt senden | Heimnetz |
| Beispiel-Passwort oder gar kein Passwort möglich | hoch | Server startet damit nicht, mindestens 12 Zeichen | Internet |
| Fremde Webseiten konnten im Browser eines angemeldeten Benutzers Aktionen auslösen (CSRF) | mittel | Anfragen von fremden Seiten werden abgelehnt | immer |
| Skripte und „URL abrufen“ erreichen interne Adressen, z. B. Zugangsdaten des Hosters (SSRF) | mittel | Interne Adressen gesperrt, auch über Umwege wie Weiterleitungen | Internet |
| Passwörter mit schnellem Verfahren gespeichert (SHA-256 in Schleife) | mittel | Argon2id; alte Hashes werden beim nächsten Login ersetzt | immer |
| Container mit mehr Rechten als nötig | mittel | Fast alle Sonderrechte entzogen | immer |
| Sicherheitsupdates des Grundsystems im Container kamen nicht sicher an | mittel | `update` holt die Grundimages mit | immer |
| Ein ausgetauschter Download im Release wäre als Update des Programms installiert worden (28.12.2026) | mittel | Das Programm installiert nur noch Ausgaben mit Echtheitsnachweis von GitHub (Artifact Attestation). Er belegt Repo, Branch und Workflow, nicht aber, dass der Code selbst harmlos ist | Programm |
| Datenbanken mit Zugängen für alle Konten auf dem Host lesbar | niedrig | Nur noch für den Dienst (root) lesbar | immer |
| Zwei Bibliotheken mit bekannten Lücken (SQLite, RSA) | niedrig bis mittel | aktualisiert; ein GitHub-Workflow (`streambot-audit.yaml`) prüft jetzt jede Woche und bei jeder Änderung der Abhängigkeiten | immer |
| Stream-Keys, Tokens und Passwörter unverschlüsselt in Datenbank und Sicherungen | mittel | Verschlüsselt (XChaCha20-Poly1305), Schlüssel getrennt in `schluessel/`; vorhandene Daten und Sicherungen werden beim Start umgestellt | immer |
| Schutz-Kopfzeilen fehlten (Einbetten in fremde Seiten) | niedrig | ergänzt | immer |
| WebSocket nach der Einrichtung im Heimnetz ohne Passwort: Eine fremde Webseite im Browser könnte ihn ansprechen (27.12.2026) | hoch | Neue Installationen und neue Benutzer bekommen ein zufälliges Passwort. Bestehende Benutzer ohne Passwort tragen es unter *Mein Konto* selbst ein | Heimnetz |
| Zuschauertext mit `~name~` konnte globale Variablen ausgeben (27.12.2026) | mittel | Eingesetzter Text wird nicht noch einmal nach Platzhaltern durchsucht | immer |
| Login-Sperre griff nicht bei vielen gleichzeitigen Versuchen (27.12.2026) | mittel | Die Sperre wird unmittelbar vor jeder Prüfung noch einmal abgefragt | immer |
| Zuschauertext konnte über Discord-Webhooks `@everyone` auslösen und JSON oder Adressen verändern (27.12.2026) | niedrig bis mittel | Werte werden passend maskiert, `@everyone` gilt nur, wenn der Streamer es selbst schreibt | immer |
| Der Dienst für Updates schrieb als root in einen Ordner, in den auch der Container schreibt (27.12.2026) | niedrig | Er schreibt jetzt nach `stand/`, für den Container nur lesbar | immer |
| Rollen über den Discord-Bot konnten bei ähnlichen Namen an die falsche Person gehen (27.12.2026) | niedrig | Nur noch genaue Treffer | immer |
| Overlays liefen unter derselben Adresse wie die Weboberfläche: Das Overlay eines anderen Benutzers konnte deren Anmeldung ausnutzen (28.12.2026) | hoch | Overlays laufen auf dem WebSocket-Port, für den Browser eine andere Herkunft. Alte Adressen werden umgeleitet | Heimnetz |
| Wer den Hauptordner benutzt, hatte darin auch die Ordner der anderen Benutzer (28.12.2026) | mittel | Ordner anderer Benutzer sind für Dateizugriffe und Overlay-Adressen gesperrt | immer |
| Skripte jedes Benutzers erreichten Geräte im Heimnetz (28.12.2026) | mittel | Ohne Admin-Rechte gesperrt, der Admin kann es je Benutzer erlauben | immer |
| Ein neuer Benutzer mit dem Namen eines gelöschten bekam dessen Daten, und offene Verbindungen eines gelöschten blieben bestehen (28.12.2026) | mittel | Alte Daten werden beiseitegelegt, Verbindungen beim Löschen getrennt | immer |
| Ein Benutzer konnte Multistream-Port, Festplatte oder Arbeitsspeicher für alle belegen (28.12.2026) | niedrig | Ports nur einmal vergeben; ohne Admin-Rechte höchstens 5 GB Dateien und 16 Skripte zugleich | immer |
| Skripte und Actions, auch importierte, konnten den Streamschlüssel für den OBS-Eingang, das SRT-Passwort, Discord-Webhooks und über OBS dessen Stream-Key lesen oder gespeicherte Stream-Keys an eine andere Adresse senden lassen (28.12.2026) | hoch | Funktionen für Zugangsdaten und Verbindungen gehen nur noch in der Weboberfläche (`sb-core/src/rechte.rs`) | immer |
| Ein hochgeladenes Overlay von Fremden bekam das WebSocket-Passwort und damit alle Rechte (28.12.2026) | hoch | Neu hochgeladene Overlays bekommen eine eigene Adresse, dürfen nur lesen und laufen im Browser abgeschottet, bis der Streamer sie freigibt | mit WebSocket-Passwort |

## Noch offen

1. **Benutzer teilen sich einen Server.** Jeder kommt nur an seine eigenen Daten, aber es bleibt ein Programm für alle:
   - Im Internetbetrieb laufen Overlays und Weboberfläche ab Werk unter derselben Adresse, weil nach außen nur Port 443 offen ist. Benutzen dort Leute mit, denen du nicht vertraust, `COMPOSE_FILE=docker-compose.yml:docker-compose.overlays.yml` in die `.env` eintragen, Port 8443 (TCP) öffnen und `update --immer` aufrufen.
   - Die Overlays der Benutzer teilen sich untereinander eine Adresse. Zugänge speichern sie dort nicht.
   - Jeder Benutzer kann eine Verbindung zu einem beliebigen OBS einstellen. OBS auf jedem PC deshalb mit Passwort schützen.
   - Rechenzeit und Bandbreite sind nicht je Benutzer begrenzt. Admins dürfen alles.
2. **Der zweite Faktor ist freiwillig.** Jeder schaltet ihn unter *Übersicht → Zweiter Faktor* selbst ein. Er schützt die Weboberfläche. Der WebSocket für Overlays hat sein eigenes Passwort, und das App-Passwort für das Stream Deck darf Actions starten und Funktionen aufrufen, aber keine Benutzer, Dateien oder Anmeldung ändern.
3. **Die Verschlüsselung der Zugänge hat Grenzen.** Sie schützt, wenn nur `data/`, eine Datenbank oder eine Sicherung in falsche Hände gerät. Wer root auf dem Server hat oder die ganze Festplatte (auch ein VM-Abbild), findet dort auch den Schlüssel. Dagegen hilft beim Hoster eine Festplattenverschlüsselung.
   - Nicht verschlüsselt sind Actions, Skripte, Variablen, Punkte und Zitate. Tokens deshalb nicht direkt in Skripte oder Variablen schreiben. Auch die Werte in der `.env` stehen im Klartext.
   - Den Schlüssel kann nur ein Admin herunterladen, nach erneuter Passworteingabe, und die Datei ist mit einem eigenen Passwort verschlüsselt (Argon2id). Im Heimnetz laufen diese Passwörter wie der Login über http: Wer dort den Netzwerkverkehr mitlesen kann, könnte sie abfangen.
   - Kopien und VM-Abbilder von vor der Umstellung enthalten die Zugänge weiter im Klartext.
4. **Sicherungen liegen ab Werk nur auf demselben Server.** Unter *Übersicht → Tägliche Sicherungen* lässt sich ein zweiter Ort einstellen (Nextcloud mit eigenem App-Passwort oder WebDAV, z. B. ein NAS). Dorthin geht die Datenbank jedes Benutzers, der das einschaltet. Overlays, Sounds und Benutzerliste sind nicht dabei, dafür `data/` und `overlay-server/overlays/` regelmäßig kopieren. `schluessel/` einmal an einen dritten Ort.
5. **Container laufen als root**, wenn auch mit stark beschnittenen Rechten.
6. **Programme ohne `wss`** können sich im Internetbetrieb nicht verbinden, z. B. das Giveaway-Tool. OBS-Overlays, das Stream-Deck-Plugin und das Dock funktionieren über https.
7. **Freigegebene Overlays und Skripte dürfen viel.** Neu hochgeladene Overlays dürfen nur anzeigen, das wirkt aber nur mit WebSocket-Passwort. Freigegebene, mitgelieferte und schon vor dieser Änderung hochgeladene bekommen es und können damit Actions starten, in den Chat schreiben und Variablen lesen. Auch eingeschränkte sehen den Chat und dürfen Adressen im Internet abrufen. Skripte dürfen chatten, bannen, OBS steuern und Dateien im eigenen Ordner ändern, auch dort eingetragene Overlay-Adressen anderer Dienste lesen.
8. **Die Zeit-Bibliothek `chrono` wird nicht mehr gepflegt.** Eine Lücke ist nicht bekannt, sie sollte aber irgendwann ersetzt werden.

## Was du beim Hoster selbst erledigen musst

- Betriebssystem aktuell halten (`unattended-upgrades`), SSH nur mit Schlüssel.
- In der Firewall des Hosters nur 80 und 443 (TCP), 9000 bis 9009 (UDP, nur für Multistream) und SSH öffnen.
- Datenschutz: Der Server speichert Zuschauernamen, Punkte und Sehzeiten. Bei einem Hoster brauchst du in der Regel einen Vertrag zur Auftragsverarbeitung (AV-Vertrag), am einfachsten bei einem Anbieter in der EU. Das ist ein Hinweis, keine Rechtsberatung.
