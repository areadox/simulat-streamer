// Hilfe als kleines Wiki: Seiten mit Seitenleiste, Suche und Links (#hilfe/<seite>).
// Die Nachschlage-Seiten (Trigger, Schritte, Funktionen) werden aus dem laufenden Server erzeugt
// und sind deshalb immer aktuell.
'use strict';

const Wiki = (() => {
  const c = s => `<code>${esc(s)}</code>`;
  const link = (id, text) => `<a href="#hilfe/${id}">${esc(text)}</a>`;
  const tipp = html => `<div class="wiki-tipp">${html}</div>`;
  const tabelle = (kopf, zeilen) => `<table class="tabelle wiki-tab"><thead><tr>${kopf.map(k => `<th>${k}</th>`).join('')}</tr></thead><tbody>${zeilen.map(z => `<tr>${z.map(x => `<td>${x}</td>`).join('')}</tr>`).join('')}</tbody></table>`;
  const block = text => `<pre class="wiki-code">${esc(text)}</pre>`;
  let eventArgs = null;   // Beispiel-Argumente der Twitch-Ereignisse vom Server
  let vorlage = '';       // vorlage-overlay.html, Startpunkt für eigene Overlays
  // Für jede KI geeignet: Der Prompt erklärt alles Nötige, „Prompt mit Vorlage kopieren“ hängt den Code an
  const FROSCH_PROMPT = () => `Baue mir ein animiertes Maskottchen als Overlay für meinen Livestream in OBS.

Die Figur:
- Ein freundlicher, runder Frosch mit großen Augen, hellgrünem Bauch und einer kleinen Krone. Er heißt Quaki.
- Stil: Comic mit dicken dunklen Umrissen und kräftigen Farben.
- Er hüpft von rechts ins Bild, bleibt unten in der Mitte sitzen, reagiert und hüpft nach links wieder hinaus.
- Er blinzelt und atmet leicht, damit er lebendig wirkt.

So reagiert er, immer mit einer kurzen Sprechblase, in der der Name steht:
- Follow: winkt und freut sich
- Sub: macht einen hohen Sprung, Herzen steigen auf
- Bits: fängt mit der Zunge eine Münze
- Raid: hüpft aufgeregt hin und her und nennt die Zahl der Zuschauer
- Chatbefehl !quak: bläst die Backen auf und quakt

Technik:
- Eine einzige HTML-Datei, 1920 × 1080, durchsichtiger Hintergrund.
- Zeichne den Frosch als SVG direkt in der Datei. Kopf, Augen, Mund, Arme und Beine sind eigene Gruppen, damit sie sich einzeln bewegen.
- Keine fremden Bilder, Bibliotheken oder Schriften aus dem Internet.
- Kommen mehrere Ereignisse, spielt er sie nacheinander ab.
- Namen und Chattexte nur mit textContent einsetzen, nie mit innerHTML.
- Mit ?test=1 in der Adresse zeigt er ohne Verbindung alle Reaktionen nacheinander.
- Nimm die Vorlage unten als Grundlage. Den Teil „VERBINDUNG“ übernimmst du unverändert, die Karte ersetzt du durch den Frosch.

Diese Daten kommen in der Funktion ereignis(name, daten) an:
- Der Name des Zuschauers steht wie in der Vorlage in daten.user.
- Twitch.Follow, Twitch.Sub
- Twitch.Cheer: daten.bits = Anzahl der Bits
- Twitch.Raid: daten.viewers = Anzahl der Zuschauer
- Twitch.ChatMessage: daten.text = Text der Chatnachricht
Trage alle, die du brauchst, oben bei EREIGNISSE ein.

Gib mir die vollständige Datei aus, ohne etwas abzukürzen.`;

  // ---------- Seiten ----------
  // text: HTML oder Funktion, die HTML liefert (für erzeugte Seiten)
  const SEITEN = [
    // Los geht's
    { id: 'start', gruppe: 'Los geht’s', titel: 'Willkommen', text: () => `
      <p>Der <b>Simulat-Streamer</b> ist ein Nachbau von Streamer.bot, der ohne Windows im Hintergrund auf einem Server läuft. Er reagiert auf Ereignisse aus Twitch, OBS und dem Chat und führt dann <b>Actions</b> aus: Chatnachrichten schicken, Overlays ansteuern, Sounds abspielen, Szenen wechseln, Punkte verteilen und vieles mehr.</p>
      <h3>So hängt alles zusammen</h3>
      <p><b>Ereignis</b> (z. B. jemand folgt) → <b>Trigger</b> einer Action passt → die <b>Schritte</b> der Action laufen nacheinander ab.</p>
      <div class="wiki-karten">
        ${[['erste-schritte', 'Erste Schritte', 'In 10 Minuten zur ersten eigenen Action'],
           ['actions', 'Actions', 'Trigger, Schritte und Platzhalter verstehen'],
           ['overlays', 'Overlays', 'Alerts, Shoutouts und Werbung in OBS'],
           ['community', 'Community', 'Punkte, Discord, Meldungen, Gruppen'],
           ['spenden', 'Spenden', 'StreamElements, Streamlabs, Ko-fi, PayPal'],
           ['skripte', 'Skripte', 'JavaScript mit dem CPH-Objekt'],
           ['probleme', 'Häufige Probleme', 'Wenn etwas nicht klappt']]
          .map(([id, t, d]) => `<a class="wiki-karte" href="#hilfe/${id}"><b>${t}</b><span>${d}</span></a>`).join('')}
      </div>
      <p class="hinweis">Oben links kannst du alle Seiten durchsuchen. Die Seiten unter „Nachschlagen“ werden direkt aus dem Server erzeugt und zeigen immer den aktuellen Stand.</p>` },

    { id: 'erste-schritte', gruppe: 'Los geht’s', titel: 'Erste Schritte', text: `
      <p>Nach der Installation startet der <b>Einrichtungs-Assistent</b> von selbst und führt dich durch Twitch, OBS und die Overlays. Später startest du ihn unten in der <i>Übersicht</i> wieder, deine Einstellungen bleiben dabei erhalten. Von Hand geht es so:</p>
      <ol class="wiki-schritte">
        <li><b>Twitch verbinden:</b> Tab <i>Übersicht</i> → bei <i>Kanal</i> auf <i>anmelden</i>. Den angezeigten Code auf <a href="https://www.twitch.tv/activate" target="_blank" rel="noopener">twitch.tv/activate</a> eingeben. Mehr unter ${link('twitch', 'Twitch verbinden')}.</li>
        <li><b>OBS verbinden</b> (optional): IP des Streaming-PCs, Port 4455 und Passwort eintragen, siehe ${link('obs', 'OBS')}.</li>
        <li><b>Overlays installieren:</b> Tab <i>Overlays</i> → <i>Installieren</i>, Adresse kopieren und in OBS als Browserquelle einfügen. Siehe ${link('overlays', 'Overlays')}.</li>
        <li><b>Erste Action bauen:</b> Tab <i>Actions</i> → <i>+ Neue Action</i>.
          <ul>
            <li>Bei <i>Trigger</i> auf <i>+ Trigger</i> klicken und „Follow“ wählen.</li>
            <li>Bei <i>Schritte</i> auf <i>+ Schritt</i> → Vorlage „Chatnachricht senden“, Text: ${c('Danke für den Follow, %user%!')}</li>
            <li><i>Speichern</i>.</li>
          </ul></li>
        <li><b>Testen:</b> Tab <i>Übersicht</i> → <i>Test-Ereignis</i> → „Follow“. Im Chat erscheint die Nachricht, im Tab <i>Live-Log</i> siehst du, was passiert ist.</li>
      </ol>
      ${tipp('Du kommst von Streamer.bot? Lies ' + link('umstieg', 'Von Streamer.bot umsteigen') + '. Fast alles heißt gleich.')}` },

    { id: 'oberflaeche', gruppe: 'Los geht’s', titel: 'Die Weboberfläche', text: () => tabelle(['Im Menü', 'Wofür'], [
        ['Übersicht', 'Auf einen Blick: Kacheln für Twitch, OBS, Overlays und Dienste, letzte Ereignisse, Test-Ereignis, Mein Konto, Sichern'],
        ['Dashboard', 'Deine eigene Seite für den Stream: Chat, Titel, OBS, Umfragen und mehr als Kacheln. ' + link('dashboard', 'Mehr')],
        ['Dienste & Tools', 'Alle Dienste an einer Stelle: Status, an/aus, Einstellungen. ' + link('dienste', 'Mehr') + '<br>Weitere Streamer-Tools herunterladen'],
        ['Overlays', 'Fertige Overlays installieren, alle zusammen im Bild anordnen, eigene hochladen. ' + link('overlays', 'Mehr')],
        ['Soundboard', 'Sounds mit GIFs per Knopf, Chatbefehl oder Kanalpunkte. ' + link('soundboard', 'Mehr')],
        ['Multistream', 'Gleichzeitig auf Twitch, YouTube und Kick, mit eigener Tonspur pro Plattform. ' + link('multistream', 'Mehr')],
        ['OBS', 'Verbindung zu OBS, Mikrofon je Szene, Quellen je Spiel, Overlays je Szene. ' + link('obs', 'Mehr')],
        ['Streamplan & Checkliste', 'Deinen Zeitplan bei Twitch pflegen. ' + link('streamplan', 'Mehr') + '<br>Was vor dem Livegehen zu tun ist. ' + link('checkliste', 'Mehr')],
        ['Actions & Timer', 'Actions mit dem grafischen Editor bauen. ' + link('editor', 'Mehr') + '<br>Actions regelmäßig auslösen. ' + link('timer', 'Mehr') + '<br>Globale Variablen ansehen und ändern. ' + link('variablen', 'Mehr')],
        ['Befehle', 'Chatbefehle wie !discord anlegen. ' + link('befehle', 'Mehr') + '<br>Zitate aus dem Stream sammeln. ' + link('zitate', 'Mehr')],
        ['Kanalpunkte', 'Kanalpunkte-Belohnungen anlegen und mit einer Action verknüpfen. ' + link('kanalpunkte', 'Mehr')],
        ['Chat-Schutz', 'Spam, Links und Geschrei aus dem Chat halten. ' + link('chatschutz', 'Mehr')],
        ['Offline-Tools', 'Info-Bot und Spiele-Bots für den Chat, solange kein Stream läuft. ' + link('offline', 'Mehr')],
        ['Aktivitäten & Auswertung', 'Wer gefolgt ist, abonniert, gespendet oder Kanalpunkte eingelöst hat, mit Filtern. ' + link('aktivitaeten', 'Mehr') + '<br>Wie läuft der Stream? Zuschauer, Chat, Titel und Kategorie im Verlauf. ' + link('auswertung', 'Mehr') + '<br>Chat oder Ereignisse vorlesen lassen, nur für dich hörbar. ' + link('vorlesen', 'Mehr')],
        ['Community', 'Punkte, Discord, Meldungen, Nutzergruppen. ' + link('community', 'Mehr')],
        ['Live-Log', 'Alles, was gerade passiert: Ereignisse, ausgeführte Actions, Fehler'],
        ['Benutzer & Update', 'Nur für Admins: Server aktualisieren, weitere Streamer anlegen. ' + link('benutzer', 'Mehr')],
        ['Hilfe & Fehler melden', 'Dieses Wiki, <a href="#ueber">Fehler melden</a>, von wem das Programm ist, verwendete Open-Source-Software'],
      ]) + '<p>Teilen sich mehrere Seiten einen Eintrag im Menü, wechselst du oben auf der Seite zwischen ihnen.</p>' },

    { id: 'dashboard', gruppe: 'Los geht’s', titel: 'Dashboard', text: `
      <p>Im Tab <i>Dashboard</i> stellst du dir zusammen, was du beim Streamen brauchst: Chat, Stream-Infos, Zahlen, OBS, Umfragen, Werbung, Soundboard, Notizen und mehr.</p>
      <h3>Einrichten</h3>
      <ol class="wiki-schritte">
        <li>Klick auf <b>Anpassen</b>. Mit <b>+ Kachel</b> kommt etwas dazu, ✕ entfernt eine Kachel, ⚙ öffnet ihre Einstellungen.</li>
        <li>Zieh Kacheln an der Titelzeile an ihren Platz und ändere unten rechts die Größe.</li>
        <li><b>Fertig</b> beendet das Anpassen. Gespeichert wird von selbst, auf dem Server, also für alle deine Geräte.</li>
      </ol>
      <p>Mit <b>+ Seite</b> legst du weitere Dashboards an, zum Beispiel eins für die Vorbereitung und eins für den Stream. <b>Eigenes Fenster</b> öffnet die Seite ohne Menü, praktisch für den zweiten Bildschirm.</p>
      <h3>Giveaway, Musik, Chat-Collection und Subathon</h3>
      <p>Auch deine eigenen Programme bekommen hier Kacheln: <b>Giveaway</b> startet, lost aus und zeigt die Gewinner, <b>Musik</b> steuert Jellyfin Stream Music, <b>Chat-Collection</b> lässt Zuschauer ziehen, und <b>Subathon-Timer</b> gibt Zeit dazu oder startet die Happy Hour. Die Programme müssen dafür im Tab <i>Dienste</i> verbunden sein, der Subathon-Timer braucht sein Overlay in OBS.</p>
      <p>Auf den Karten im Tab <i>Dienste</i> führt <b>Steuern</b> zum Reiter des Programms mit derselben Bedienung. In Actions, bei Kanalpunkten und auf dem Stream Deck geht es mit dem Schritt <i>Overlay-Aktion</i>.</p>
      <h3>Das Creator Dashboard von Twitch</h3>
      <p>Twitch verbietet es, sein Creator Dashboard in andere Seiten einzubauen. Darum gibt es zwei Wege:</p>
      <ul>
        <li>Die wichtigsten Funktionen daraus sind eigene Kacheln: Titel und Kategorie, Chat mit Löschen und Timeout, Aktivitäten, Clip, Marker, Raid, Werbung, Umfrage und Vorhersage.</li>
        <li>Die Kachel <b>Twitch Creator Dashboard</b> öffnet die Original-Seiten als eigene Fenster.</li>
      </ul>
      <p>Den Twitch-Player und den Original-Chat erlaubt Twitch nur auf Seiten mit https oder unter <code>localhost</code>. Sonst öffnen sie sich als Fenster.</p>
      ${tipp('Umfragen, Vorhersagen und Werbung gibt es bei Twitch nur für Affiliates und Partner.')}` },

    // Verbindungen
    { id: 'twitch', gruppe: 'Verbindungen', titel: 'Twitch verbinden', text: `
      <p>Der Server meldet sich per <b>Gerätecode</b> an, du brauchst also keinen Browser auf dem Server.</p>
      <ol class="wiki-schritte">
        <li>Tab <i>Übersicht</i> → Kachel <i>Twitch</i> → bei <b>Kanal</b> auf <i>anmelden</i>.</li>
        <li>Es erscheint ein Code. Öffne <a href="https://www.twitch.tv/activate" target="_blank" rel="noopener">twitch.tv/activate</a>, gib ihn ein und erlaube den Zugriff.</li>
        <li>Optional ein <b>Bot-Konto</b> genauso anmelden. Am besten in einem privaten Browserfenster, in dem du mit dem Bot angemeldet bist. Ohne Bot schreibt der Server mit deinem Kanal.</li>
      </ol>
      <h3>Hinweis „Berechtigungen fehlen“</h3>
      <p>Neue Funktionen brauchen manchmal weitere Twitch-Rechte. Dann erscheint in der Übersicht <i>Kanal neu anmelden</i>. Einmal neu anmelden, fertig; alles andere bleibt erhalten.</p>
      <h3>Für den Admin: die Twitch-Anwendung</h3>
      <p>Einmalig für den ganzen Server: Auf <a href="https://dev.twitch.tv/console/apps" target="_blank" rel="noopener">dev.twitch.tv/console/apps</a> eine Anwendung registrieren (Redirect-URL ${c('http://localhost')}, Client-Typ <i>Öffentlich</i>) und die Client-ID in der ${c('.env')} als ${c('TWITCH_CLIENT_ID')} eintragen. Beim Programm für Windows, Mac und Linux ist schon eine eingebaut, da entfällt das.</p>
      ${tipp('Welche Ereignisse von Twitch kommen, siehst du unter ' + link('trigger', 'Trigger') + '.')}` },

    { id: 'obs', gruppe: 'Verbindungen', titel: 'OBS', text: `
      <p>Im Tab <i>OBS</i> stellst du alles ein, was der Server in OBS für dich tut.</p>
      <h3>Verbinden</h3>
      <ol class="wiki-schritte">
        <li>In OBS: <i>Werkzeuge → WebSocket-Servereinstellungen</i> → <i>WebSocket-Server aktivieren</i>. Port ist normalerweise 4455. Unter <i>Verbindungsinformationen anzeigen</i> steht das Passwort.</li>
        <li>In der Weboberfläche: <i>OBS</i> → <i>Verbindung</i> → <i>Einstellen</i> → IP-Adresse des Streaming-PCs, Port und Passwort eintragen. Läuft OBS auf demselben PC wie das Programm, ist die Adresse ${c('127.0.0.1')}.</li>
        <li>Läuft OBS auf einem anderen Gerät als der Server, muss die Windows-Firewall dort Port 4455 im Heimnetz erlauben.</li>
      </ol>
      <p>Danach kannst du in Actions Szenen wechseln, Quellen ein- und ausblenden, Filter schalten oder jede andere OBS-Anfrage schicken (${c('obs.request')}). Siehe ${link('funktionen', 'Funktionen')} → OBS.</p>
      ${tipp('Der Server verbindet sich nach einem OBS-Neustart von selbst wieder.')}
      <h3>Mikrofon je Szene</h3>
      <p>Unter <i>Mikrofon</i> legst du fest, in welchen Szenen man dich hört. Wähle dein Mikrofon aus und stelle jede Szene ein:</p>
      ${tabelle(['Einstellung', 'Beim Wechsel in die Szene'], [
        ['Zu hören', 'Das Mikrofon geht an, auch wenn du es vorher selbst stummgeschaltet hast.'],
        ['Stumm', 'Das Mikrofon geht aus, im Stream und in der Aufnahme von OBS. In Discord hört man dich weiter.'],
        ['Nicht ändern', 'Der Server nimmt nur zurück, was er selbst stummgeschaltet hat. Hattest du das Mikrofon schon vorher von Hand stumm, bleibt es stumm.'],
      ])}
      <p>Schaltest du das Mikrofon von Hand um, bleibt es so bis zum nächsten Szenenwechsel. Der Server schaltet erst um, wenn OBS den Wechsel meldet. Sag also in den ersten Augenblicken nach dem Wechsel nichts, was niemand hören soll. Benennst du eine Szene um, während der Server verbunden ist, merkt er sich den neuen Namen.</p>
      <h3>Spiele-Quellen</h3>
      <p>Welche Quelle bei welchem Spiel zu sehen ist. Siehe ${link('steam', 'Steam')}.</p>
      <h3>Overlays je Szene</h3>
      <p>Mit einem Haken ist das Overlay in der Szene zu sehen. Es gilt für ${link('overlays', '„Alle Overlays zusammen“')}, dort stellst du auch Position und Größe ein.</p>` },

    { id: 'zugaenge', gruppe: 'Verbindungen', titel: 'Zugänge (Sounds und GIFs)', text: `
      <p>Mit zwei kostenlosen API-Schlüsseln kannst du im Soundboard direkt nach Sounds und GIFs suchen und sie mit einem Klick übernehmen. Eingetragen werden sie im Tab <b>Dienste</b> unter <b>Spiele, Sounds und GIFs</b>. Beim Speichern prüft der Server den Schlüssel gleich.</p>
      ${tabelle(['Dienst', 'Wofür', 'Schlüssel holen'], [
        ['Freesound', 'Sounds, nur mit CC0-Lizenz (frei nutzbar ohne Namensnennung)', 'bei freesound.org anmelden, dann <a href="https://freesound.org/docs/api/authentication.html" target="_blank" rel="noopener">API-Schlüssel beantragen</a> (freesound.org/apiv2/apply)'],
        ['KLIPY', 'GIFs', 'im <a href="https://klipy.com/blog/klipy-partner-panel" target="_blank" rel="noopener">KLIPY Partner Panel</a> registrieren und eine App anlegen'],
      ])}
      <p>Danach im Soundboard-Dialog auf <b>🔍 Freie Sounds suchen</b> oder <b>🔍 GIFs suchen</b> klicken.</p>
      ${tipp('Freesound erlaubt die kostenlose Schnittstelle für nicht-kommerzielle Nutzung. Bei GIFs gilt: Viele stammen aus Filmen oder Serien, die Rechte daran liegen nicht bei dir.')}` },

    { id: 'dienste', gruppe: 'Verbindungen', titel: 'Dienste verwalten', text: `
      <p>Im Tab <b>Dienste</b> stehen alle Dienste mit Status: grün läuft, rot hat ein Problem, grau ist aus. Der Schalter schaltet den Dienst ein oder aus, <i>Einstellen</i> öffnet seine Einstellungen.</p>
      <p>Ein Klick auf den Namen klappt eine Karte ein, dann stehen dort nur noch Name und Status. Mit <b>Alle einklappen</b> geht das für alle auf einmal. Der Browser merkt sich, was eingeklappt ist.</p>
      <h3>Reiter für deine Tools</h3>
      <p>Verbundene Programme wie das Giveaway-Tool, Jellyfin Stream Music oder die Chat-Collection bekommen neben „Dienste“ einen eigenen Reiter mit ihrer Bedienung und ihren Einstellungen. ${link('eve', 'EVE Online')} hat einen Reiter, sobald du es eingerichtet oder bei den Offline-Tools installiert hast. Was nicht verbunden ist, bekommt keinen.</p>
      <p>Die Einstellungen eines Programms stehen in seinem Reiter unter <b>Einstellungen</b>. Geänderte Werte schickst du mit <b>Speichern</b> an das Programm, es übernimmt sie sofort. Das geht, solange es läuft und verbunden ist. Passwörter, Tokens, Dateien und die Verbindung zum Server stellst du nur im Programm selbst ein.</p>
      <p>Bei Jellyfin Stream Music wählst du die OBS-Quellen für den Ton aus einer Liste aus, sortiert nach Szenen, oder legst sie mit <b>Neue Quelle anlegen</b> gleich in der gewünschten Szene an. Dafür muss OBS mit dem Server verbunden sein.</p>
      <h3>Updates deiner Tools und Plugins</h3>
      <p>Der Server merkt sich, welche Version deine Tools, das OBS-Plugin und das Stream-Deck-Plugin zuletzt gemeldet haben, und vergleicht sie jede Stunde mit GitHub, solange die Weboberfläche offen ist. Gibt es etwas Neueres, steht es auf der Übersicht und im Tab <a href="#tools">Tools herunterladen</a>.</p>
      <h3>Tangia, Sound Alerts und andere</h3>
      <p>Diese Dienste haben keine offene Schnittstelle. Der Server kann ihr Overlay ein- und ausblenden, Preise und Sounds stellst du weiter auf ihrer Webseite ein.</p>
      <ol>
        <li><i>Dienste → + Dienst hinzufügen</i> und den Dienst wählen.</li>
        <li>Den Link eintragen, den der Dienst für die Browserquelle in OBS anzeigt, und speichern.</li>
        <li>Die alte Browserquelle des Dienstes aus OBS entfernen, sonst kommt alles doppelt.</li>
      </ol>
      <p>Normalerweise läuft das Overlay in ${link('overlays', '„Alle Overlays zusammen“')} mit, dort legst du auch die Position fest. Lässt sich ein Dienst nicht einbetten, legt der Server in der gerade aktiven OBS-Szene eine eigene Browserquelle an. Für weitere Szenen kopierst du die Quelle in OBS.</p>
      ${tipp('Der Overlay-Link ist geheim. Wer ihn kennt, kann dein Overlay öffnen.')}` },

    { id: 'websocket', gruppe: 'Verbindungen', titel: 'WebSocket für Overlays', text: `
      <p>Overlays verbinden sich wie bei Streamer.bot per WebSocket mit dem Server, Port <b>8080</b>. Alle Overlays und Tools, die mit Streamer.bot reden, funktionieren auch hier.</p>
      ${tabelle(['Anfrage', 'Was sie tut'], [
        [c('Authenticate'), 'Anmelden mit dem WebSocket-Passwort'],
        [c('Subscribe') + ' / ' + c('UnSubscribe'), 'Ereignisse abonnieren, z. B. ' + c('{"Twitch": ["Follow"]}')],
        [c('DoAction'), 'Action nach Name oder ID starten, mit Argumenten'],
        [c('GetActions') + ', ' + c('GetCommands') + ', ' + c('GetGlobals') + ', ' + c('GetGlobal'), 'Listen abfragen'],
        [c('GetEvents') + ', ' + c('GetInfo') + ', ' + c('GetBroadcaster'), 'Infos zum Server und Kanal'],
        [c('SendMessage'), 'Chatnachricht senden'],
        [c('ExecuteCodeTrigger'), 'Löst den Trigger <i>Custom.CodeTrigger</i> aus'],
      ])}
      <h3>Eigene Programme anzeigen</h3>
      <p>Meldet sich ein Programm nach der Anmeldung mit ${c('{"request": "ToolAnmelden", "tool": "giveaway_tool", "name": "Giveaway-Tool", "version": "1.0"}')}, steht es im Status als verbunden. ${c('stand')} und ${c('fehler')} zeigen dazu einen kurzen Text und lassen sich mit derselben Anfrage ändern. Die Karten dazu findest du im Tab <i>Dienste</i> unter <b>Meine Tools</b>.</p>
      <h3>Mehrere Benutzer</h3>
      <p>Damit ein Overlay zum richtigen Streamer gehört, verbindet es sich mit ${c('ws://<server>:8080/u/<name>')} oder meldet sich mit dem eigenen WebSocket-Passwort an. Die Adressen im Tab <i>Overlays</i> enthalten das schon (${c('endpoint=/u/<name>')}).</p>` },

    { id: 'kanalwache', gruppe: 'Verbindungen', titel: 'Kanalwache', text: `
      <p>Kanalwache merkt, wenn einer deiner Lieblingskanäle live geht, und meldet das diesem Server. Daran hängst du eine Action, die zum Beispiel in den Chat schreibt, eine Nachricht nach Discord schickt oder ein Overlay auslöst.</p>
      <ol>
        <li>In Kanalwache unter <i>Einstellungen → Simulat-Streamer</i> die Adresse ${c('ws://<server>:8080/u/<name>')} und das WebSocket-Passwort eintragen und einschalten.</li>
        <li>In der Kanalliste bei jedem Kanal, der gemeldet werden soll, das Funk-Symbol anklicken.</li>
        <li>Hier eine Action mit dem Trigger <i>Kanalwache: Lieblingskanal ist live</i> anlegen, z. B. mit dem Schritt „Chatnachricht senden“ und dem Text ${c('%user% ist gerade live gegangen: %url%')}.</li>
      </ol>
      <p>Mit einer Bedingung auf <i>Kanal (Login)</i> gilt eine Action nur für einen bestimmten Kanal. Startet ein Stream innerhalb von 15 Minuten neu, wird er nicht noch einmal gemeldet.</p>
      ${tipp('Kanalwache muss dafür laufen, auch im Infobereich. Kanäle, die beim Start von Kanalwache schon live sind, werden nicht gemeldet.')}` },

    { id: 'internet', gruppe: 'Verbindungen', titel: 'Aus dem Internet erreichbar', text: `
      <p>Es gibt zwei Wege. Welcher passt, hängt davon ab, wo der Server steht.</p>
      <h3>Server im Heimnetz: nur Kick und Ko-fi</h3>
      <p>Kick und Ko-fi schicken Ereignisse an eine öffentliche https-Adresse. Die bekommst du kostenlos mit Tailscale Funnel. Von außen erreichbar ist dann nur der Webhook-Port 8092 mit diesen Adressen und, wenn du sie einschaltest, der öffentlichen Befehlsseite und der Spendenseite. Weboberfläche und Overlays bleiben im Heimnetz, am Router musst du nichts öffnen.</p>
      <ol class="wiki-schritte">
        <li>Als Admin im Tab <i>Dienste</i> die Karte <b>Adresse für Kick und Ko-fi</b> einschalten.</li>
        <li>Nach ein paar Sekunden erscheint <i>Bei Tailscale anmelden</i>. Dort einloggen oder ein kostenloses Konto anlegen und auf <i>Connect</i> klicken.</li>
        <li>Danach erscheint <i>Funnel erlauben</i>. Einmal bestätigen.</li>
        <li>Die Karte wird grün und zeigt deine Adresse. Zum Prüfen im Browser öffnen, es erscheint „Simulat-Streamer: Webhooks“. Beim ersten Mal kann das bis zu 10 Minuten dauern.</li>
        <li>Bei Kick und Ko-fi steht jetzt unter <i>Einstellen</i> die komplette Adresse zum Kopieren.</li>
      </ol>
      ${tipp('Im Tailscale-Konto beim Gerät „streambot“ auf <i>Disable key expiry</i> klicken, sonst musst du dich nach etwa 6 Monaten neu anmelden.')}
      <h3>Server im Internet, z. B. bei einem Hoster</h3>
      <p>Das wählst du bei der Installation mit ${c('./install.sh')}. Du brauchst eine Domain, die auf den Server zeigt. Der Server ist dann nur über https erreichbar, das Zertifikat holt er sich selbst. Dazu gelten strengere Regeln:</p>
      <ul>
        <li>Passwörter brauchen mindestens 12 Zeichen, und jeder Benutzer hat immer ein WebSocket-Passwort.</li>
        <li>Der Multistream nimmt nur Streams mit SRT-Passwort an.</li>
        <li>Skripte und Actions dürfen keine internen Adressen abrufen.</li>
      </ul>
      <p>Offen sein müssen die Ports <b>80</b> und <b>443</b> (TCP) und für den Multistream <b>9000 bis 9009</b> (UDP).</p>
      <p><b>OBS zu Hause steuern:</b> Dafür die Karte <i>OBS zu Hause (Tailscale)</i> einschalten und anmelden, Tailscale auch auf dem Streaming-PC installieren und bei OBS dessen Tailscale-Adresse eintragen (beginnt mit ${c('100.')}).</p>
      <p>Den Standort änderst du später, indem du ${c('./install.sh')} noch einmal startest. Danach die Overlay-Adressen in OBS neu eintragen.</p>
      <h3>Login-Sperre</h3>
      <p>Nach 10 verschiedenen falschen Passwörtern ist eine Adresse 15 Minuten gesperrt. Das gilt überall, auch im Heimnetz. Ein Stream Deck mit altem Passwort löst die Sperre nicht aus.</p>` },

    // Actions bauen
    { id: 'actions', gruppe: 'Actions bauen', titel: 'Actions: Grundlagen', text: `
      <p>Eine <b>Action</b> besteht aus:</p>
      <ul>
        <li><b>Triggern</b>: Wann soll sie laufen? Zum Beispiel bei einem Follow, einem Chatbefehl oder alle 10 Minuten. Eine Action kann mehrere Trigger haben. ${link('trigger', 'Alle Trigger')}</li>
        <li><b>Schritten</b> (Sub-Actions): Was soll passieren? Sie laufen von oben nach unten ab. ${link('schritte', 'Alle Schritte')}</li>
        <li><b>Argumenten</b>: Daten zum Ereignis, z. B. wer gefolgt hat. Du nutzt sie als ${link('platzhalter', 'Platzhalter')} wie ${c('%user%')}.</li>
      </ul>
      <h3>Gruppe und Warteschlange</h3>
      <p>Die <b>Gruppe</b> sortiert Actions nur in der Liste. Eine <b>Warteschlange</b> sorgt dafür, dass Actions mit demselben Warteschlangen-Namen nacheinander laufen statt gleichzeitig, z. B. damit Alerts sich nicht überlappen. Leer = parallel. ${link('warteschlangen', 'Warteschlangen und Verlauf')}</p>
      <h3>Eine Action aus einer anderen starten</h3>
      <p>Mit dem Schritt <i>Andere Action starten</i> oder ${c('CPH.RunAction("Name")')}. Die Argumente werden mitgegeben.</p>
      <h3>Action vorzeitig beenden</h3>
      <p>Schritt <i>Action beenden</i>, oder im Skript ${c('return false')}.</p>` },

    { id: 'editor', gruppe: 'Actions bauen', titel: 'Der Action-Editor', text: `
      <ul>
        <li><b>+ Trigger</b> öffnet die Auswahl mit Suche. Mit <b>+ Bedingung</b> am Trigger läuft die Action nur, wenn etwas passt: Du wählst aus Listen, z. B. <i>Belohnung ist genau Hydrate</i>, <i>Zuschauerzahl von 5 bis …</i>, <i>Nachricht enthält hallo</i> oder <i>ist VIP: Ja</i>.</li>
        <li><b>+ Schritt</b> bietet alle Schritt-Typen, alle Funktionen (Twitch, OBS, Sound, Punkte …) und fertige <b>Vorlagen</b>.</li>
        <li>Der Schritt <b>Overlay-Aktion …</b> steuert deine Overlays über Auswahllisten: Alerts zeigen, Zeit beim Subathon ändern, Soundboard, Roulette, Maskottchen, Shoutout, Abspann, Overlays ein- und ausblenden.</li>
        <li>Mit den Pfeilen änderst du die Reihenfolge, das Häkchen schaltet einen Schritt aus, ohne ihn zu löschen.</li>
        <li><i>Wenn … dann … sonst</i> und <i>Schleife</i> haben eigene Bereiche, in die du weitere Schritte legst.</li>
        <li>Der Schalter <b>JSON</b> zeigt die ganze Action als Text. Praktisch zum Kopieren oder für Dinge, die der Editor (noch) nicht anbietet.</li>
        <li><b>Ausführen</b> startet die Action sofort zum Testen (ohne Ereignis-Argumente).</li>
      </ul>
      ${tipp('Teste mit <i>Übersicht → Test-Ereignis</i>, dann hast du echte Argumente wie %user%. Im <i>Live-Log</i> siehst du jeden Schritt und Fehler.')}` },

    { id: 'platzhalter', gruppe: 'Actions bauen', titel: 'Platzhalter und Argumente', text: `
      <p>In fast jedem Textfeld kannst du Platzhalter verwenden. Sie werden beim Ausführen ersetzt:</p>
      ${tabelle(['Schreibweise', 'Wird ersetzt durch', 'Beispiel'], [
        [c('%name%'), 'ein Argument der Action', c('Danke %user% für %bits% Bits!')],
        [c('~name~'), 'eine dauerhaft gespeicherte globale Variable', c('Tode heute: ~tode~')],
      ])}
      <p>Gibt es das Argument nicht, bleibt der Text unverändert stehen (z. B. ${c('%gibtsnicht%')}).</p>
      <h3>Woher kommen Argumente?</h3>
      <ul>
        <li>Vom <b>Ereignis</b>: Welche es gibt, steht bei jedem ${link('trigger', 'Trigger')}.</li>
        <li>Von <b>Chatbefehlen</b>: ${c('%input0%')}, ${c('%rawInput%')} usw., siehe ${link('befehle', 'Befehle')}.</li>
        <li>Von <b>Schritten</b>: z. B. <i>Zufallszahl</i> oder <i>URL abrufen</i> schreiben ihr Ergebnis in ein Argument (Feld „in Argument“). Funktionen haben das Feld <i>Ergebnis in</i>.</li>
        <li>Von <b>DoAction</b> über WebSocket oder von ${c('CPH.SetArgument')} im Skript.</li>
      </ul>
      <h3>Die wichtigsten Argumente</h3>
      ${tabelle(['Argument', 'Bedeutung'], [
        [c('user'), 'Anzeigename (z. B. „Anna_99“)'], [c('userName'), 'Login-Name, klein (z. B. „anna_99“)'], [c('userId'), 'Twitch-ID'],
        [c('message'), 'Chatnachricht'], [c('bits'), 'Anzahl Bits'], [c('viewers'), 'Zuschauer beim Raid'], [c('tier'), 'Abo-Stufe'],
        [c('rewardName') + ', ' + c('rawInput'), 'Kanalpunkte-Belohnung und eingegebener Text'],
      ])}` },

    { id: 'bedingungen', gruppe: 'Actions bauen', titel: 'Bedingungen und Schleifen', text: () => `
      <p>Der Schritt <b>Wenn … dann … sonst</b> vergleicht zwei Werte. Beide dürfen Platzhalter enthalten. Groß- und Kleinschreibung ist egal; sind beide Werte Zahlen, wird als Zahl verglichen.</p>
      ${tabelle(['Vergleich', 'Bedeutung'], [
        ['ist gleich / ist nicht gleich', c('equals') + ' / ' + c('notEquals')], ['enthält / enthält nicht', c('contains') + ' / ' + c('notContains')],
        ['beginnt mit / endet mit', c('startsWith') + ' / ' + c('endsWith')], ['größer, kleiner (oder gleich)', c('greaterThan') + ', ' + c('lessThan') + ', ' + c('greaterOrEqual') + ', ' + c('lessOrEqual')],
        ['ist leer / ist nicht leer', c('isEmpty') + ' / ' + c('isNotEmpty')], ['passt auf Regex', c('regex') + ', z. B. ' + c('^!(hi|hallo)')],
        ['Argument gibt es / gibt es nicht', c('exists') + ' / ' + c('notExists') + ', als Wert nur den Namen ohne %, z. B. ' + c('targetUser')],
      ])}
      <h3>Beispiel: nur große Cheers</h3>
      ${block('Trigger: Bits (Cheer)\nWenn  %bits%  größer oder gleich  1000\n  dann: Sound abspielen  jubel.mp3\n  sonst: Chatnachricht  Danke für %bits% Bits, %user%!')}
      <p>Regex-Vergleiche ignorieren Groß- und Kleinschreibung und können alles, was übliche reguläre Ausdrücke können (Gruppen, ${c('\\d')}, ${c('{2,5}')} …).</p>
      <h3>Zufall</h3>
      <p>Der Schritt <b>Zufällig einer davon</b> führt genau einen seiner Schritte aus, z. B. einen von fünf Begrüßungstexten.</p>
      <h3>Schleife</h3>
      <p><b>Schleife (solange …)</b> wiederholt ihre Schritte, solange der Vergleich stimmt (höchstens „höchstens Durchläufe“-mal). Mit <i>Schleife verlassen</i> brichst du vorher ab. Den Zähler erhöhst du z. B. mit einem Skript oder einer globalen Variable.</p>` },

    { id: 'befehle', gruppe: 'Actions bauen', titel: 'Chatbefehle', text: `
      <p>Tab <i>Befehle</i> → <i>+ Neuer Befehl</i>. Ein Befehl hat einen Namen, einen oder mehrere Auslöser (${c('!discord')}, ${c('!dc')}), Rechte und einen Cooldown.</p>
      <p>Dann in einer Action den Trigger <b>Chatbefehl</b> wählen und den Befehl auswählen.</p>
      ${tabelle(['Argument', 'Inhalt bei „!so Anna toll“'], [
        [c('command'), c('!so')], [c('commandName'), 'Name des Befehls'], [c('rawInput'), c('Anna toll')],
        [c('input0') + ', ' + c('input1') + ' …', c('Anna') + ', ' + c('toll')], [c('inputCount'), '2'],
        [c('user') + ', ' + c('userName') + ', ' + c('message') + ' …', 'wie bei der Chatnachricht'],
      ])}
      <h3>Rechte</h3>
      <p><i>Alle</i>, <i>Abonnenten</i>, <i>VIPs</i>, <i>Moderatoren</i>, <i>Nur Kanal</i>. Höhere Rollen dürfen immer auch das, was niedrigere dürfen.</p>
      <h3>Cooldown</h3>
      <p>Gesamt (für alle) und pro Nutzer, jeweils in Sekunden.</p>
      ${tipp('Eingebaute Befehle wie !punkte, !top und !zitat musst du nicht anlegen. Mehr dazu: ' + link('community', 'Community → Punkte') + ', ' + link('zitate', 'Befehle → Zitate'))}
      <h3>Stream Together</h3>
      <p>Teilst du dir bei Twitch den Chat mit anderen Streamern, bekommt der Bot auch die Nachrichten aus deren Chats. Unter <i>Befehle → Stream Together</i> schaltest du einzeln ein, was er damit darf: anzeigen, Befehle, Punkte, Begrüßung, Actions, Zahlen und Chat-Schutz. Am Anfang zeigt er sie nur an.</p>
      <p>In Actions steht dann in ${c('%sharedChatSource%')} der Kanal des Mitstreamers, und ${c('isFromSharedChatGuest')} ist ${c('true')}. Mit den Triggern <i>Stream Together: Chat verbunden</i> und <i>Chat getrennt</i> reagierst du auf Anfang und Ende.</p>
      <h3>Liste für das Twitch-Panel</h3>
      <p>Unter <i>Befehle → Für das Twitch-Panel</i> stehen alle eingeschalteten Chatbefehle, auch die aus Community, Soundboard und Overlays. Haken setzen, Beschreibungen anpassen, <b>Text kopieren</b> und bei Twitch in ein Text-Panel einfügen. Befehle für Moderatoren sind erst einmal abgewählt.</p>
      <p><b>Öffentliche Befehlsseite:</b> Einschalten, Bild herunterladen, bei Twitch in ein Panel hochladen und die Adresse der Seite als Link eintragen. Zuschauer sehen dort die angehakten Befehle, immer auf dem neuesten Stand. Dafür braucht der Server eine Adresse im Internet, siehe ${link('internet', 'Aus dem Internet erreichbar')}.</p>
      <p>Selbst ins Panel schreiben kann der Server nicht, weil Twitch das Programmen nicht erlaubt.</p>` },

    { id: 'kanalpunkte', gruppe: 'Actions bauen', titel: 'Kanalpunkte', text: `
      <p>Im Tab <i>Kanalpunkte</i> siehst du alle Belohnungen deines Kanals.</p>
      <ol>
        <li><b>+ Neue Belohnung</b>: Name, Kosten und auf Wunsch Beschreibung, Farbe, Abklingzeit und Limits eintragen. Die Belohnung erscheint sofort bei Twitch.</li>
        <li>Rechts bei <b>Beim Einlösen starten</b> eine Action wählen. Mit <i>+ Neue Action anlegen …</i> entsteht eine fertige Action, die im Chat dankt. Die kannst du dann im Editor erweitern, z. B. mit Sound, OBS-Szene oder Overlay.</li>
        <li>Mit <i>🎬 Overlay-Aktion wählen …</i> löst die Belohnung direkt etwas in deinen Overlays aus, z. B. einen Alert, einen Soundboard-Eintrag oder 5 Minuten mehr beim Subathon. Die passende Action entsteht von selbst.</li>
        <li><b>Testen</b> tut so, als hätte jemand die Belohnung eingelöst. Die Action läuft dann wirklich.</li>
      </ol>
      ${tabelle(['Argument', 'Inhalt'], [
        [c('user') + ', ' + c('userName'), 'wer eingelöst hat'], [c('rewardName'), 'Name der Belohnung'], [c('rewardCost'), 'Kosten'],
        [c('rawInput'), 'eingegebener Text (wenn die Belohnung einen Text verlangt)'], [c('rewardId') + ', ' + c('redemptionId'), 'IDs für Skripte'],
      ])}
      <h3>Belohnungen aus dem Twitch-Dashboard</h3>
      <p>Die kannst du genauso mit einer Action verknüpfen. Ändern, pausieren oder löschen lassen sie sich aber nur im Dashboard, weil Twitch das nur der App erlaubt, die sie angelegt hat. Legst du sie hier neu an, geht alles auch hier und per Action.</p>
      <h3>In Actions und Skripten</h3>
      <p>Funktion ${c('twitch.updateReward')} (z. B. ${c('{"reward": "Hydrate!", "paused": true}')}) oder im Skript ${c('CPH.PauseReward("Hydrate!")')}, ${c('CPH.UpdateRewardCost("Hydrate!", 50, true)')} usw. Siehe ${link('cph', 'CPH-Befehle')}.</p>
      ${tipp('Ist „Einlösungen gleich als erledigt markieren“ aus, landen Einlösungen in der Warteschlange im Twitch-Dashboard. Mit ' + c('CPH.TwitchRedemptionFulfill()') + ' (erledigt) oder ' + c('CPH.TwitchRedemptionCancel()') + ' (Punkte zurück) schließt du die aktuelle Einlösung aus der Action heraus ab.')}
      ${tipp('Kanalpunkte gibt es bei Twitch nur für Affiliates und Partner. Nach dem Update den Kanal in der Übersicht einmal neu anmelden, damit das Recht „Kanalpunkte verwalten“ dazukommt.')}` },

    { id: 'timer', gruppe: 'Actions bauen', titel: 'Timer', text: `
      <p>Tab <i>Timer</i> → <i>+ Neuer Timer</i>. Entweder ein <b>Abstand in Sekunden</b> (z. B. 900 = alle 15 Minuten) oder ein <b>Cron-Ausdruck</b> für feste Zeiten (6 Felder: Sekunde Minute Stunde Tag Monat Wochentag, in deiner Ortszeit).</p>
      ${tabelle(['Cron', 'Bedeutung'], [[c('0 */15 * * * *'), 'alle 15 Minuten (Sekunde 0)'], [c('0 0 20 * * Fri'), 'freitags um 20:00'], [c('0 30 * * * *'), 'jede Stunde um :30']])}
      <p>In der Action den Trigger <b>Timer abgelaufen</b> wählen und den Timer auswählen. Argumente: ${c('timerName')}, ${c('timerId')}, ${c('timerInterval')}.</p>
      ${tipp('Soll ein Timer nur während des Streams laufen? Am Anfang der Action eine Bedingung auf eine Variable prüfen, die eine zweite Action bei <i>Stream startet</i> / <i>Stream endet</i> setzt.')}` },

    { id: 'chatschutz', gruppe: 'Actions bauen', titel: 'Chat-Schutz', text: `
      <p>Auf der Seite <i>Chat-Schutz</i> prüft der Bot jede Nachricht bei Twitch, YouTube und Kick, bevor Befehle, Punkte, Actions und das Chat-Overlay sie bekommen. Schlägt ein Filter an, löscht er die Nachricht. Eingeschaltet wird das mit dem Schalter ganz oben.</p>
      <h3>Die Filter</h3>
      ${tabelle(['Filter', 'Schlägt an bei'], [
        ['Werbe-Bots', 'typischen Nachrichten wie „Best viewers on …“'],
        ['Gesperrte Wörter', 'Wörtern aus deiner Liste. Mit * am Ende auch bei allen Wörtern, die so anfangen'],
        ['Links', 'Adressen aller Art, auch getarnt wie „seite (dot) com“. Erlaubte Seiten trägst du ein'],
        ['Großbuchstaben', 'Nachrichten, die fast nur aus Großbuchstaben bestehen. Kurze Zurufe und Emotes zählen nicht'],
        ['Zeichen-Spam', 'demselben Zeichen viele Male hintereinander, Zeichenbildern und aufgetürmten Zeichen'],
        ['Zu viele Emotes', 'mehr Emotes und Emojis, als du erlaubst'],
        ['Zu lange Nachrichten', 'mehr Zeichen, als du erlaubst. Dieser Filter ist zuerst aus'],
        ['Wiederholungen', 'demselben Text mehrmals in kurzer Zeit. Befehle und kurze Zurufe wie „gg“ zählen nicht'],
        ['Zu viele Nachrichten', 'vielen Nachrichten eines Zuschauers in wenigen Sekunden'],
      ])}
      <h3>Wer ausgenommen ist</h3>
      <p>Du, deine Moderatoren und dein Bot-Konto immer. VIPs, Abonnenten und einzelne Namen stellst du ein. Andere Bots, die keine Moderatoren sind, trägst du am besten bei den Namen ein.</p>
      <h3>Links kurz erlauben</h3>
      <p>Schreibt ein Moderator ${c('!permit @name')} in den Chat, darf dieser Zuschauer eine Minute lang Links schreiben. Befehl und Dauer kannst du ändern.</p>
      <h3>Eigene Action dazu</h3>
      <p>Der Trigger <i>Chat-Schutz: Nachricht entfernt</i> startet eine Action. Argumente: ${c('user')}, ${c('userName')}, ${c('message')}, ${c('filter')}, ${c('timeout')}.</p>
      ${tipp('Bei YouTube kostet jedes Löschen etwas vom Tageskontingent, das der Bot auch zum Lesen braucht. Bei Kick braucht der Bot zwei Rechte mehr, die Seite sagt dir, wie das geht.')}` },

    { id: 'offline', gruppe: 'Actions bauen', titel: 'Offline-Tools', text: `
      <p>Der Bot läuft auf dem Server und nicht in OBS. Er liest deinen Chat also auch mit, wenn du nicht streamst und dein PC aus ist. Im Tab <i>Offline-Tools</i> installierst du, was er dort tun soll. <b>Entfernen</b> löscht ein Tool samt Einstellungen wieder.</p>
      <p>Sobald du live gehst, schalten sich alle Offline-Tools von selbst ab, nach dem Stream wieder ein. Deine eigenen Befehle, Timer und Actions laufen im Stream wie gewohnt.</p>
      <h3>Info-Bot</h3>
      <ul>
        <li><b>Fragen und Antworten</b>: Trag Befehle wie ${c('!discord')} oder ganze Fragen wie ${c('wann streamst du')} ein und dazu die Antwort.</li>
        <li><b>Nächster Stream</b>: ${c('{naechster}')} liest den nächsten Termin aus deinem Zeitplan bei Twitch. Den pflegst du im Tab <i>Streamplan</i>.</li>
        <li><b>Begrüßung</b>: Wer schreibt, während kein Stream läuft, bekommt auf Wunsch eine Nachricht. Sie ist zuerst ausgeschaltet.</li>
      </ul>
      <h3>Chat aufräumen</h3>
      <p>Leert den ganzen Twitch-Chat, wenn eine einstellbare Zeit lang niemand geschrieben hat, zuerst sind das 30 Minuten. Nach einem Stream zählt die Zeit ab dem Streamende. Im Stream bleibt der Chat immer stehen.</p>
      <h3>EVE Online</h3>
      ${tabelle(['Befehl', 'Antwort'], [
        [c('!preis PLEX') + ', ' + c('!preis 100 Tritanium'), 'günstigstes Angebot und höchstes Gebot in Jita, bei PLEX auf dem gemeinsamen Markt'],
        [c('!pilot Name'), 'Corporation, Allianz und Sicherheitsstatus. Auch mit @ und dem Namen eines Zuschauers. Ohne Namen kommt der gemerkte Pilot, sonst der, den du eingetragen hast'],
        [c('!ichbin Name'), 'merkt sich den Piloten des Zuschauers. Mit einem anderen Namen ändert er ihn, mit „weg“ löscht er ihn'],
        [c('!system Jita'), 'Sicherheit, Sprünge und Abschüsse der letzten Stunde'],
        [c('!eve'), 'ob der Spielserver läuft und wie viele Piloten online sind'],
      ])}
      <p>Ist dein Giveaway-Tool mit dem Server verbunden, nimmt es die gemerkten Piloten von hier. Dann funktioniert ${c('!ichbin')} auch im Stream.</p>
      <p>Eine Anmeldung bei EVE Online ist dafür nicht nötig. Die Befehle kannst du umbenennen und mit dem Schalter davor einzeln an- und abwählen.</p>
      ${tipp('Mit <b>Ausprobieren</b> unten auf der Seite siehst du die Antwort, ohne dass etwas im Chat erscheint.')}` },

    { id: 'variablen', gruppe: 'Actions bauen', titel: 'Globale Variablen', text: `
      <p>Globale Variablen behalten ihren Wert über Actions hinweg, z. B. für Zähler. <b>Dauerhafte</b> Variablen überstehen einen Neustart, <b>flüchtige</b> nicht.</p>
      <ul>
        <li>Schritte <i>Globale Variable setzen</i> und <i>Globale Variable lesen</i> (liest in ein Argument).</li>
        <li>Platzhalter ${c('~name~')} für dauerhafte Variablen direkt im Text.</li>
        <li>Im Skript: ${c('CPH.GetGlobalVar("tode")')}, ${c('CPH.SetGlobalVar("tode", 5)')}.</li>
        <li>Overlays lesen sie per WebSocket mit ${c('GetGlobal')}.</li>
      </ul>
      <h3>Beispiel: Todeszähler</h3>
      ${block('function execute() {\n  const n = (CPH.GetGlobalVar("tode") || 0) + 1;\n  CPH.SetGlobalVar("tode", n);\n  CPH.SendMessage("Tod Nummer " + n + " 💀");\n  return true;\n}')}` },

    { id: 'skripte', gruppe: 'Actions bauen', titel: 'Skripte (JavaScript)', text: () => `
      <p>Für alles, was mit Schritten zu umständlich ist, gibt es den Schritt <b>Skript</b>. Statt C# wie bei Streamer.bot schreibst du <b>JavaScript</b>. Das Objekt ${c('CPH')} und die Argumente in ${c('args')} gibt es wie gewohnt.</p>
      ${block('function execute() {\n  const wer = args.user;\n  const wurf = CPH.Between(1, 6);\n  CPH.SendMessage(wer + " würfelt eine " + wurf);\n  CPH.SetArgument("wurf", wurf);   // für spätere Schritte: %wurf%\n  return true;                      // false = Action beenden\n}')}
      <ul>
        <li>Alles läuft der Reihe nach; ${c('CPH.Wait(1000)')} wartet eine Sekunde.</li>
        <li>${c('console.log(...)')} und ${c('CPH.LogInfo(...)')} schreiben ins Live-Log.</li>
        <li>Jede Funktion aus ${link('funktionen', 'Funktionen')} erreichst du mit ${c('CPH.Call("name", {…})')}.</li>
        <li>Zugangsdaten und Stream-Keys sind für Skripte gesperrt. Trotzdem nur Skripte von Leuten nehmen, denen du vertraust: Sie dürfen chatten, bannen und Dateien ändern.</li>
        <li>Dateien nur im eigenen Dateiordner (${c('CPH.ReadFile')}, ${c('CPH.WriteFile')}).</li>
      </ul>
      <p>Alle Befehle stehen unter ${link('cph', 'CPH-Befehle')}.</p>
      <h3>C#-Code aus Streamer.bot übernehmen</h3>
      <p>Im Skript-Schritt auf <b>C# aus Streamer.bot einfügen …</b> klicken, den ganzen Code aus „Execute C# Code“ einfügen und <b>Übersetzen</b>. Der Server übersetzt ihn nach JavaScript, z. B.:</p>
      ${tabelle(['C#', 'JavaScript'], [
        [c('CPH.TryGetArg("user", out string user);'), c('let user = CPH.TryGetArg("user", "string");')],
        [c('int n = CPH.GetGlobalVar<int>("n");'), c('let n = CPH.GetGlobalVar("n");')],
        [c('$"Hallo {user}"'), c('`Hallo $' + '{user}`')],
        [c('foreach (var x in liste)'), c('for (const x of liste)')],
        [c('Thread.Sleep(1000);'), c('CPH.Wait(1000);')],
      ])}
      <p>Klappt alles, ist der Schritt sofort einsatzbereit. Nutzt der Code Dinge, die es hier nicht gibt (z. B. ${c('HttpClient')}, Stream Deck, Dateien unter Windows), stehen diese Stellen oben im Code als Kommentar und der Schritt wird ausgeschaltet, bis du sie angepasst hast. Der Originalcode steht unten als Kommentar. Beim ${link('umstieg', 'Import')} passiert das automatisch.</p>` },

    // Overlays & Sounds
    { id: 'overlays', gruppe: 'Overlays & Sounds', titel: 'Overlays', text: `
      <p>Der Server liefert Overlays selbst aus, ein eigener Webserver ist nicht nötig.</p>
      <ol class="wiki-schritte">
        <li>Tab <i>Overlays</i> → bei <i>Fertige Overlays</i> auf <b>Installieren</b> (Alert, Shoutout, Werbung, Sound). Die passenden Actions werden mit angelegt.</li>
        <li>Auf der Karte des Overlays auf <b>Adresse kopieren</b> und sie in OBS als <b>Browserquelle</b> einfügen. Server, Port und dein Benutzer stehen schon drin.</li>
        <li>Mit <b>Vorschau</b> daneben siehst du das Overlay mit Testdaten direkt im Browser, in OBS erscheint davon nichts.</li>
        <li>Mit <b>Einstellungen</b> öffnest du die Einstellseite des Overlays. Sie speichert direkt auf dem Server. Beim Shoutout trägst du dort deine bekannten Streamer mit Text und eigenem Sound (MP3) ein.</li>
        <li>Im Menü <b>⋯</b> der Karte liegen <b>▶ In OBS testen</b>, <b>Aktualisieren</b> und <b>Entfernen</b>.</li>
        <li>Testen: <i>Übersicht → Test-Ereignis → Follow</i>.</li>
      </ol>
      <h3>Ein Link für alle Overlays</h3>
      <p>Im Tab <i>Overlays</i> gibt es oben den Reiter <b>Alle Overlays zusammen</b>. Dort klickst du auf <b>Adresse für OBS kopieren</b> und fügst sie in OBS als <i>eine</i> Browserquelle mit 1920 × 1080 ein. Darin laufen alle Overlays gleichzeitig, die einzelnen Overlay-Quellen brauchst du dann nicht mehr.</p>
      <ul>
        <li>Mit <b>Vorschau starten</b> siehst du alle Overlays im Testmodus übereinander.</li>
        <li>In der Liste ein Overlay anklicken, dann in der Vorschau mit der Maus <b>verschieben</b>, an der <b>Ecke unten rechts ziehen</b>, um die Größe zu ändern, oder X, Y und Größe eintippen. Mit <b>Raster</b> blendest du Hilfslinien ein (rosa = Bildmitte); bei <i>Einrasten</i> springen Position und Ecke auf die Linien, mit gedrückter Alt-Taste nicht. Die Bildmitte zieht immer an, und <b>↔ mittig</b> / <b>↕ mittig</b> setzen den sichtbaren Inhalt des Overlays genau in die Mitte.</li>
        <li>Mit dem Häkchen schaltest du ein Overlay ganz aus.</li>
        <li>Deine eigenen Overlays liegen immer hinter allen anderen, damit ein Hintergrund nichts verdeckt.</li>
        <li>Nach OBS-Szene unterscheiden: bei <b>Bearbeiten für</b> eine Szene wählen. Häkchen, Position und Größe gelten dann nur dort, zum Beispiel der Chat beim Spielen klein in der Ecke und bei „Just Chatting“ groß. Bei „Alle Szenen“ siehst du unter <b>Erscheint in</b>, wo ein Overlay gezeigt wird. Ausgeblendete Overlays sind auch nicht zu hören.</li>
        <li>Damit das klappt, muss die Browserquelle mit der gemeinsamen Adresse in jeder dieser Szenen liegen (in OBS kopieren und als Referenz einfügen). Benennst du eine Szene in OBS um, wähle sie hier neu aus.</li>
        <li>Alles wird sofort gespeichert. OBS übernimmt es nach ein paar Sekunden von selbst.</li>
      </ul>
      <p>Beim Alert-Overlay lädst du in der Einstellseite pro Alert-Art ein eigenes Bild und einen eigenen Rahmen hoch.</p>
      <h3>Eigene Overlays</h3>
      <p>Einen eigenen Alert zusammenklicken, eine fertige HTML-Datei hochladen, mit einer Vorlage selbst bauen oder eine KI bauen lassen: Wie das geht, steht unter ${link('eigene-overlays', 'Eigene Overlays bauen')}.</p>
      <h3>Aktualisieren</h3>
      <p><b>Aktualisieren</b> im Menü ⋯ holt neue Versionen der HTML-Dateien. Deine Einstellungen und eigene Sounds bleiben erhalten.</p>
      <p>Ein roter Punkt am Menü ⋯ heißt: Für dieses Overlay gibt es eine neue Version. Meistens kommt sie mit dem Server-Update, <b>Zum Server-Update</b> im Menü führt dorthin. Danach sind installierte Overlays von selbst aktuell.</p>
      <h3>Entfernen</h3>
      <p><b>Entfernen</b> im Menü ⋯ nimmt ein fertiges Overlay wieder weg, auch aus <i>Alle Overlays zusammen</i>. Du wählst, was mit dem Rest passiert:</p>
      <ul>
        <li><b>Einstellungen behalten:</b> Texte, Sounds und Bilder bleiben gespeichert, die zugehörigen Actions und Befehle werden nur ausgeschaltet. Nach dem nächsten <b>Installieren</b> ist alles wie vorher.</li>
        <li><b>Alles löschen:</b> Einstellungen, Dateien, Actions und Befehle des Overlays sind endgültig weg.</li>
      </ul>
      <p>Hattest du das Overlay in OBS als eigene Browserquelle, lösche sie dort auch.</p>
      <h3>Overlay-Passwort</h3>
      <p><b>Adressen in OBS erneuern</b> oben im Tab erzeugt auf Wunsch ein neues zufälliges Passwort und trägt die neuen Adressen in deine Browserquellen ein. OBS muss dafür verbunden sein. Browser-Docks in OBS und andere Programme änderst du von Hand, die Werte dafür zeigt der Server danach an.</p>` },

    { id: 'eigene-overlays', gruppe: 'Overlays & Sounds', titel: 'Eigene Overlays bauen', text: () => `
      <p>Wie viel Arbeit ein eigenes Overlay macht, hängt davon ab, was es werden soll:</p>
      ${tabelle(['Du möchtest', 'So geht es', 'Aufwand'], [
        ['eine eigene Einblendung bei einem Chatbefehl oder einer Belohnung', '<a href="#hilfe/eigene-overlays" data-sprung="alert">Eigener Alert im Baukasten</a>', 'leicht, nur klicken'],
        ['eine fertige HTML-Datei nutzen, z. B. eine Szene', '<a href="#hilfe/eigene-overlays" data-sprung="datei">Datei hochladen</a>', 'leicht, nur hochladen'],
        ['etwas ganz Neues, das auf Follows, Chat oder Actions reagiert', '<a href="#hilfe/eigene-overlays" data-sprung="vorlage">Mit der Vorlage bauen</a>', 'etwas HTML und JavaScript'],
        ['etwas ganz Neues, ohne selbst zu programmieren', '<a href="#hilfe/eigene-overlays" data-sprung="ki">Von einer KI bauen lassen</a>', 'leicht, braucht oft ein paar Anläufe'],
      ])}

      <h3 data-anker="alert">Eigener Alert im Baukasten</h3>
      <ol class="wiki-schritte">
        <li>Tab <i>Overlays</i> → beim Overlay <i>Alerts</i> auf <b>Einstellungen</b>. Ist es noch nicht da, zuerst <b>Installieren</b>.</li>
        <li><b>+ Eigener Alert</b> anklicken und den Auslöser wählen: Chatbefehl, Kanalpunkte-Belohnung oder die erste Nachricht eines Zuschauers im Stream.</li>
        <li><b>Eigenes Design (Baukasten)</b> wählen und Texte, Bilder und Formen im Bild anordnen.</li>
        <li><b>Speichern</b>.</li>
      </ol>

      <h3 data-anker="datei">Fertige Datei hochladen</h3>
      <ol class="wiki-schritte">
        <li><a href="#overlays/eigene">Overlays → Eigene Overlays</a> öffnen und <b>Eigenes Overlay hochladen</b> aufklappen.</li>
        <li>Bei <i>In Ordner</i> einen Namen eintragen, z. B. ${c('mein-overlay')}. Dann die HTML-Datei mit ihren Bildern und Sounds auf das Feld ziehen, höchstens 50 MB pro Datei.</li>
        <li><b>Adresse kopieren</b> und in OBS als <b>Browserquelle</b> mit 1920 × 1080 einfügen.</li>
      </ol>
      <p>Du kannst es auch in <b>Alle Overlays zusammen</b> aufnehmen. Dort ist es anfangs ausgeschaltet und liegt immer hinter den fertigen Overlays.</p>

      <h3 data-anker="vorlage">Mit der Vorlage bauen</h3>
      <p>Die Vorlage ist ein kleines, fertiges Overlay: Sie zeigt eine Karte bei Follow, Sub und Raid. Die Verbindung zum Server ist schon drin, du änderst nur Aussehen und Inhalt.</p>
      <div class="knoepfe"><a class="knopf primaer" href="vorlage-overlay.html" download="mein-overlay.html">Vorlage herunterladen</a><button data-wiki-kopie="vorlage">Code kopieren</button></div>
      <ol class="wiki-schritte">
        <li>Vorlage herunterladen und mit einem Texteditor öffnen.</li>
        <li>Oben bei <b>AUSSEHEN</b> Farben, Größe und Position ändern, bei <b>INHALT</b> die Texte.</li>
        <li>Wie oben beschrieben hochladen.</li>
        <li>Ansehen: <b>Vorschau</b> öffnen und hinten an die Adresse ${c('&test=1')} anhängen. Ohne das bleibt die Seite leer, bis etwas passiert.</li>
        <li>Testen: Adresse in OBS einfügen, dann <i>Übersicht → Test-Ereignis → Follow</i>.</li>
      </ol>
      <p>Lädst du eine geänderte HTML-Datei unter demselben Namen hoch, lädt OBS sie nach etwa 20 Sekunden von selbst neu. Hast du nur Bilder oder andere Dateien ersetzt, klicke in OBS bei der Browserquelle auf <i>Aktualisieren</i>.</p>
      <details><summary>Code der Vorlage ansehen</summary>${block(vorlage)}</details>

      <h3>Auf andere Ereignisse reagieren</h3>
      <p>Trage das Ereignis bei ${c('EREIGNISSE')} ein und ergänze in ${c('ereignis()')} eine Zeile dafür. Der Name des Zuschauers steht immer in ${c('wer')}.</p>
      ${tabelle(['Ereignis', 'Wann', 'Zusätzliche Daten'], [
        [c('Twitch.Follow'), 'neuer Follower', ''],
        [c('Twitch.Sub') + ', ' + c('Twitch.ReSub'), 'neuer oder verlängerter Sub', c('daten.cumulative') + ' = Monate (nur ReSub)'],
        [c('Twitch.GiftBomb'), 'mehrere Subs verschenkt', c('daten.gifts') + ' = Anzahl'],
        [c('Twitch.Cheer'), 'Bits', c('daten.bits')],
        [c('Twitch.Raid'), 'Raid', c('daten.viewers')],
        [c('Twitch.ChatMessage'), 'Chatnachricht', c('daten.text')],
        [c('General.Custom'), 'Nachricht aus einer deiner Actions', 'was du mitschickst'],
      ])}
      <p>Beispiel für Bits: oben ${c('"Cheer"')} zur Liste bei ${c('Twitch')} hinzufügen, dann in ${c('ereignis()')}:</p>
      ${block('if (name === "Twitch.Cheer") zeige(daten.bits + " Bits", wer);')}
      <p>Alle Ereignisse stehen unter ${link('trigger', 'Trigger')}, alle Anfragen an den Server unter ${link('websocket', 'WebSocket für Overlays')}.</p>

      <h3>Aus einer Action steuern</h3>
      <p>So löst alles, was eine Action starten kann, dein Overlay aus: Chatbefehl, Kanalpunkte, Timer oder Stream Deck. Nimm in der Action den Schritt <b>JSON an Overlays senden</b>:</p>
      ${block('{"overlay": "mein-overlay", "titel": "Hype!", "text": "%user% feiert mit"}')}
      <p>Die Vorlage zeigt das sofort an. Baust du mehrere Overlays, gib jedem in der Datei einen eigenen Namen statt ${c('mein-overlay')}, damit nur das richtige reagiert.</p>

      <h3 data-anker="ki">Von einer KI bauen lassen</h3>
      <p>Das geht mit jeder KI, die Code schreiben kann. Beschreibe genau, was zu sehen sein soll, und gib ihr die Vorlage mit, damit die Verbindung zum Server stimmt.</p>
      <h3>Beispiel: ein anderes Maskottchen</h3>
      <p>Dieser Prompt beschreibt einen Frosch statt Brummbyte. Ändere Figur, Name und Reaktionen, wie du möchtest, der Teil ab „Technik“ bleibt gleich.</p>
      <div class="knoepfe"><button class="primaer" data-wiki-kopie="prompt">Prompt mit Vorlage kopieren</button></div>
      <pre class="wiki-code wiki-prompt">${esc(FROSCH_PROMPT())}</pre>
      <ol class="wiki-schritte">
        <li><b>Prompt mit Vorlage kopieren</b> und in den Chat der KI einfügen. Der Code der Vorlage hängt schon hinten dran.</li>
        <li>Die Antwort als ${c('frosch.html')} speichern und wie oben beschrieben hochladen.</li>
        <li>Mit ${c('&test=1')} in der Vorschau ansehen.</li>
        <li>Nachbessern: Sag der KI, was dich stört, immer nur ein oder zwei Dinge auf einmal, z. B. „Die Augen größer und der Sprung langsamer“. Passt etwas nicht, hilft ihr auch ein Bildschirmfoto.</li>
        <li>Damit nicht beide erscheinen, Brummbyte in <b>Alle Overlays zusammen</b> ausschalten oder seine Browserquelle in OBS entfernen.</li>
      </ol>
      ${tipp('Gib der KI nie die kopierte Overlay-Adresse, darin steht dein WebSocket-Passwort. Die Vorlage selbst enthält keine Zugangsdaten.')}

      <h3>Was hochgeladene Overlays dürfen</h3>
      <p>Neue Overlays dürfen nur anzeigen: Sie bekommen Ereignisse und Chat, können aber keine Actions starten, nicht chatten und deine Variablen nicht lesen. Im Browser speichern sie nichts, und Videos von YouTube laufen darin nicht. Braucht dein Overlay das, gib es unter <i>Overlays → Eigene Overlays</i> frei. Overlays von Fremden lässt du besser eingeschränkt.</p>

      <h3>Wenn es nicht klappt</h3>
      <ul>
        <li><b>Bilder oder Daten aus einem anderen Ordner fehlen:</b> Eingeschränkte Overlays kommen nur an ihren eigenen Ordner. Lade alles zusammen als einen Ordner hoch.</li>
        <li><b>Nichts zu sehen:</b> Mit ${c('&test=1')} prüfen, ob die Anzeige geht. Klappt das, aber kein Test-Ereignis, die Adresse in <i>Eigene Overlays</i> neu kopieren.</li>
        <li><b>Bilder fehlen:</b> Im Code nur den Dateinamen angeben, z. B. ${c('bild.png')}, nicht ${c('C:\\Bilder\\bild.png')}. Groß- und Kleinschreibung muss stimmen.</li>
        <li><b>Keine Adresse zum Kopieren:</b> Seiten mit „einstellungen“ im Namen gelten als Einstellseite. Nenne die Datei anders.</li>
        <li><b>Fertige Overlays nicht direkt ändern:</b> Das nächste Update überschreibt ihre HTML-Dateien. Lade deine Fassung in einen eigenen Ordner hoch.</li>
      </ul>` },

    { id: 'sounds', gruppe: 'Overlays & Sounds', titel: 'Sounds', text: `
      <p>Der Server selbst hat keine Lautsprecher. Sounds laufen deshalb über das <b>Sound-Overlay</b> als Browserquelle in OBS.</p>
      <ol class="wiki-schritte">
        <li>Tab <i>Overlays</i> → <i>sound-overlay</i> installieren und die Adresse in OBS als Browserquelle einfügen. Dort <b>„Audio über OBS steuern“</b> anhaken.</li>
        <li>Sounds (mp3, wav, ogg) in den Ordner ${c('sound-overlay/sounds')} hochladen.</li>
        <li>In einer Action den Schritt <b>Sound abspielen</b> nehmen und die Datei auswählen.</li>
      </ol>
      <p>Mit <i>warten, bis der Sound fertig ist</i> laufen die nächsten Schritte erst danach. Im Skript: ${c('CPH.PlaySound("tada.mp3", 0.8, true)')}, alle stoppen mit ${c('CPH.StopAllSounds()')}.</p>
      ${tipp('Kein Ton? Prüfe, ob die Browserquelle in OBS aktiv ist und im Audiomixer nicht stumm. Ohne geöffnetes Sound-Overlay meldet der Schritt nach ein paar Sekunden „nicht abgespielt“.')}` },

    // Community
    { id: 'soundboard', gruppe: 'Overlays & Sounds', titel: 'Soundboard', text: `
      <p>Im Tab <i>Soundboard</i> legst du Einträge an. Jeder spielt einen Sound und zeigt auf Wunsch ein Bild, GIF oder Video im Stream.</p>
      <ol>
        <li>Beim ersten Mal auf <b>Jetzt installieren</b> klicken (oder im Tab <i>Overlays</i> bei <i>Soundboard</i>).</li>
        <li><b>+ Neuer Eintrag</b>: Name, Sound und Bild/GIF/Video hineinziehen. Optional ein Text darunter (${c('%user%')} = wer es ausgelöst hat), Lautstärke, Größe und Dauer.</li>
        <li>Auslösen: <b>▶</b> auf der Kachel, ein <b>Chatbefehl</b> wie ${c('!airhorn')} (mit Abklingzeit) und/oder eine <b>Kanalpunkte-Belohnung</b>. Im Dialog kannst du auch gleich eine neue Belohnung anlegen.</li>
      </ol>
      <p>Wo die Bilder erscheinen, legst du im Tab <i>Overlays</i> unter „Alle Overlays zusammen“ fest. Einträge laufen nacheinander, damit sich nichts überlagert. <b>■ Alles stoppen</b> bricht sofort ab.</p>
      ${tipp('Hinter allem steckt die Action <i>Soundboard</i>. Sie reagiert auf Chatnachrichten und Einlösungen und liest ' + c('soundboard-overlay/soundboard.json') + '. Lass sie eingeschaltet.')}` },

    { id: 'zaehler', gruppe: 'Overlays & Sounds', titel: 'Zähler', text: `
      <p>Zahlen zum Stream als Overlay: Zuschauer, Follower, Subs, Bits, Spenden, Raids, Chatnachrichten, Laufzeit und mehr. Zuschauer und Subs werden über alle verbundenen Plattformen zusammengezählt, es gibt sie aber auch einzeln.</p>
      <ol>
        <li>Tab <i>Overlays</i> → bei <i>Zähler</i> auf <b>Installieren</b>.</li>
        <li>Unter <b>Einstellungen</b> hakst du an, was zu sehen sein soll, änderst Reihenfolge und Beschriftung und wählst Leiste, Liste oder „Einer nach dem anderen“. In der Spalte <i>Jetzt</i> steht die aktuelle Zahl.</li>
        <li>YouTube und Kick zählen mit, wenn sie im Tab <i>Multistream</i> verbunden sind.</li>
      </ol>
      <p>Zähler <i>seit Streamstart</i> beginnen bei jedem Stream bei 0. Die Zuschauerzahl kommt etwa alle 20 Sekunden neu, bei YouTube jede Minute. Kicks Follower gibt Kick nicht heraus.</p>
      <p>Mehrere Zähler: in den Einstellungen oben auf <b>+ Zähler</b>. Jeder hat eine eigene Auswahl, Position und ein eigenes Aussehen. In „Alle Overlays zusammen“ hat jeder seine eigene Ebene, die du in der Vorschau an die richtige Stelle ziehst. Mit <b>Adresse nur für diesen Zähler</b> bekommst du stattdessen eine eigene Browserquelle für OBS.</p>
      <p>Einzelne Zahlen als eigene Browserquelle: an die Adresse ${c('&nur=subs')} anhängen (mehrere mit Komma, z. B. ${c('&nur=zuschauer,follower')}).</p>
      ${tipp('Test-Ereignisse zählen mit. Danach in den Einstellungen auf <b>Zähler seit Streamstart auf 0</b> klicken.')}` },

    { id: 'eve', gruppe: 'Overlays & Sounds', titel: 'EVE Online', text: `
      <p>Porträts, Logos, Schiffe und Gegenstände aus EVE Online für deine Overlays. Eine Anmeldung brauchen nur die ISK-Zähler.</p>
      <h3>Bilder übernehmen</h3>
      <ul>
        <li><b>Soundboard</b>: im Eintrag auf <b>🚀 EVE-Bilder suchen</b>.</li>
        <li><b>Roulette</b>: in den Einstellungen beim Feld auf <b>🚀</b>.</li>
        <li><b>Alerts</b>: im Baukasten bei einer Bild-Ebene auf <b>EVE-Bilder suchen</b>.</li>
      </ul>
      <p>Spieler, Corporations und Allianzen brauchen den genauen, vollständigen Namen. Bei Schiffen und Gegenständen reicht ein Teil des englischen Namens. Die Namensliste dafür lädt der Server bei der ersten Suche einmalig herunter.</p>
      <h3>Giveaway-Preise aus deinen Assets</h3>
      <ol>
        <li>Das Giveaway-Tool (mindestens Version 0.0.20) mit dem Server verbinden und dort die Steuerbefehle einschalten.</li>
        <li>Im Giveaway-Tool unter <i>Einstellungen → Preise</i> mit EVE verbinden. Diese Anmeldung bleibt im Tool, der Server braucht keine eigene.</li>
        <li><i>Dienste → <a href="#dienste/eve">EVE Online</a></i>: Assets laden, suchen und mit <b>+ Als Preis</b> übernehmen. Menge, Name und Reihenfolge änderst du direkt in der Liste. Nutzt du EVE nicht, stehen die Preise im Reiter des Giveaway-Tools.</li>
      </ol>
      <p>Der erste Preis geht an Gewinner 1, der zweite an Gewinner 2. Jede Änderung gilt sofort im Giveaway-Tool. Trennt es sich, vergisst der Server deine Assets wieder. Übergeben musst du die Preise im Spiel selbst.</p>
      <h3>ISK seit Streamstart</h3>
      <ol>
        <li>Tab <i>Dienste</i> → bei <i>EVE Online</i> auf <b>Einrichten</b> und den Schritten im Fenster folgen (eine App bei CCP anlegen, dann anmelden).</li>
        <li>Tab <i>Overlays</i> → bei <i>Zähler</i> unter <b>Einstellungen</b> die ISK-Zähler anhaken. Nur ISK als eigene Browserquelle: ${c('&nur=isk')} an die Adresse anhängen.</li>
      </ol>
      <p><b>ISK verdient</b> zählt alle Einnahmen, <b>ISK Gewinn</b> zieht Ausgaben ab. EVE Online liefert den Kontostand nur alle zwei Minuten neu, Kopfgelder kommen dazu gesammelt an. Auch Überweisungen von anderen Spielern oder eigenen Charakteren zählen als Einnahme. Beute und Erz zählen erst, wenn du sie verkaufst.</p>
      <h3>Charakter-Anzeige</h3>
      <p>Im Tab <i>Overlays</i> bei <i>EVE-Charakter</i> auf <b>Installieren</b>, dann unter <b>Einstellungen</b> einen oder mehrere Charaktere eintragen. Corporation, Allianz und Sicherheitsstatus bleiben von selbst aktuell. Das Schiff wählst du von Hand.</p>
      ${tipp('EVE Online und alle Bilder daraus gehören CCP hf. CCP erlaubt die Nutzung nicht-kommerziell, freiwillige Spenden sind in Ordnung.')}` },

    { id: 'steam', gruppe: 'Overlays & Sounds', titel: 'Steam', text: `
      <p>Zeigt im Stream, was du gerade auf Steam spielst, wie lange schon und wie viele Erfolge du hast. Ein neuer Erfolg wird eingeblendet.</p>
      <ol>
        <li>Tab <i>Dienste</i> → bei <i>Steam</i> auf <b>Einrichten</b> und den Schritten im Fenster folgen.</li>
        <li>Tab <i>Overlays</i> → bei <i>Steam</i> auf <b>Installieren</b>. Wer „Alle Overlays zusammen“ nutzt, hat es damit schon in OBS.</li>
        <li>Unter <b>Einstellungen</b> legst du fest, wo und wie lange etwas zu sehen ist.</li>
      </ol>
      <p>In „Alle Overlays zusammen“ hat Steam zwei Ebenen, die du getrennt verschiebst: <i>Steam: Spiel</i> und <i>Steam: Neuer Erfolg</i>.</p>
      <p>Der Server fragt alle 20 Sekunden bei Steam nach, ein Erfolg erscheint also etwas später als im Spiel. Bei Spielen, die nicht von Steam kommen, gibt es nur den Namen.</p>
      <h3>Quellen in OBS ein- und ausblenden</h3>
      <p>Jedem Spiel kannst du eine Quelle in OBS zuordnen. Startest du das Spiel, blendet der Server sie ein und die Quellen der anderen Spiele aus, in allen Szenen. An den Quellen selbst ändert er nichts. Einrichten: im Tab <i>OBS</i> unter <b>Spiele-Quellen</b> Spiel und Quelle wählen, einschalten und speichern. Hat ein Spiel mehrere Quellen, etwa Bild und Ton, fügst du es mehrmals hinzu. Mit <b>Löschen</b> nimmst du ein Spiel wieder aus der Liste, die Quelle in OBS bleibt. Pro Spielstart schaltet der Server einmal um. Endet das Spiel oder startet eines ohne Quelle, bleibt alles, wie es ist.</p>
      <h3>Spiele ohne Steam</h3>
      <p>An derselben Stelle trägst du Spiele ein, die es bei Steam nicht gibt: Spiel starten, „Dieses Spiel gibt es nicht bei Steam“ anhaken, sein Fenster aus der Liste wählen, Namen eintragen. Sobald das Fenster offen ist, gilt das Spiel als gestartet, für Overlay, Quellen, Kategorie und Actions. Das offene Fenster hat Vorrang, auch wenn Steam gerade ein anderes Spiel meldet. Spielzeit und Erfolge gibt es dafür nicht. Erkannt werden solche Spiele nur mit OBS unter Windows. OBS muss laufen und eine Spielaufnahme oder Fensteraufnahme haben.</p>
      <h3>Kategorie automatisch setzen</h3>
      <p>Im Tab <i>Multistream</i> unter „Kategorie automatisch setzen“ einschalten. Startest du ein Spiel, stellt der Server die Kategorie bei Twitch und Kick um. YouTube kennt über die Schnittstelle nur „Gaming“, nicht das einzelne Spiel. Heißt ein Spiel auf der Plattform anders als bei Steam, trägst du es dort unter „Ausnahmen“ ein. Eine von Hand gesetzte Kategorie bleibt, bis du ein anderes Spiel startest. Hakst du dort OBS-Szenen an, gilt in ihnen „Just Chatting“ (oder was du einträgst), und beim Verlassen kommt das Spiel zurück.</p>
      <h3>Eigene Actions</h3>
      <p>Als Trigger gibt es ${c('Steam.GameStarted')}, ${c('Steam.GameStopped')} und ${c('Steam.Achievement')}. Damit schreibst du z. B. neue Erfolge in den Chat: ${c('Neuer Erfolg: %achievement% (%achievementsUnlocked%/%achievementsTotal%)')}</p>
      ${tipp('Steam zeigt Erfolge und Spielzeit nur, wenn im Profil unter „Privatsphäre-Einstellungen“ die Spieldetails auf „Öffentlich“ stehen.')}` },

    { id: 'musik', gruppe: 'Overlays & Sounds', titel: 'Musik', text: `
      <p>Verbindet dein Programm <b>Jellyfin Stream Music</b> mit dem Server. Es läuft weiter auf dem Rechner mit OBS und auch ohne Server wie bisher.</p>
      <ol>
        <li>Im Programm unter <i>Einstellungen → Simulat-Streamer</i> die Adresse des Servers und das Overlay-Passwort eintragen. Die Adresse steht im Tab <i>Dienste</i> unter <i>Meine Tools</i>.</li>
        <li>Im Tab <i>Dienste</i> bei <i>Jellyfin Stream Music</i> auf <b>Einstellungen</b>: Songwünsche im Chat, mit Kanalpunkten und den Befehl für das laufende Lied einschalten.</li>
        <li>Für die Anzeige im Stream im Tab <i>Overlays</i> bei <i>Musik</i> auf <b>Installieren</b>.</li>
      </ol>
      <p>Wünsche schreiben Zuschauer als ${c('!sr Africa - Toto')}. Klappt ein Wunsch mit Kanalpunkten nicht, bekommt der Zuschauer seine Punkte zurück. Das geht nur bei Belohnungen, die hier im Server angelegt wurden.</p>
      <h3>Eigene Actions</h3>
      <p>Der Trigger ${c('Musik.TitelGestartet')} startet bei jedem neuen Lied, mit ${c('%song%')}, ${c('%title%')}, ${c('%artist%')} und ${c('%requestedBy%')}. Überall sonst gibt es das laufende Lied als Variable: ${c('~musikSong~')}, ${c('~musikTitel~')}, ${c('~musikInterpret~')} und ${c('~musikWunschVon~')}. Sie sind leer, wenn keine Musik läuft.</p>
      <p>Im Schritt <i>Overlay-Aktion</i> steuerst du die Musik: Pause, nächster Titel, lauter, leiser und Songwünsche an oder aus. Das geht auch vom Stream Deck.</p>` },

    { id: 'maskottchen', gruppe: 'Overlays & Sounds', titel: 'Maskottchen', text: `
      <p>Brummbyte, ein schwebender Roboterbär, fliegt bei Follows, Abos, Bits, Spenden und Raids durchs Bild, reagiert darauf und sagt den Namen in einer Sprechblase.</p>
      <ol>
        <li>Tab <i>Overlays</i> → bei <i>Maskottchen</i> auf <b>Installieren</b>. Wer „Alle Overlays zusammen“ nutzt, hat ihn damit schon in OBS.</li>
        <li>Unter <b>Einstellungen</b> legst du Größe und Haltepunkt fest, schaltest einzelne Reaktionen ab und schreibst eigene Texte.</li>
      </ol>
      <p>Im Chat reagiert er auf ${c('!winken')}, ${c('!tanzen')}, ${c('!umarmen')} und ${c('!brumm')}, höchstens alle 5 Sekunden.</p>
      <p>Aus einer eigenen Action lässt du ihn etwas sagen: Funktion <i>JSON an Overlays senden</i> mit ${c('{"areadox":"maskottchen","text":"Gleich geht es los!"}')}. Mit ${c('"aktion":"tanzen"')} statt ${c('"text"')} zeigt er eine Reaktion.</p>
      ${tipp('Mit „bleibt immer im Bild“ schwebt er dauerhaft an seinem Platz und schläft ein, wenn der Chat still ist.')}` },

    { id: 'roulette', gruppe: 'Overlays & Sounds', titel: 'Roulette', text: `
      <p>Ein oder mehrere Räder mit deinen eigenen Feldern. Das Rad erscheint im Stream, zählt herunter, dreht sich und zeigt groß an, welches Feld gezogen wurde.</p>
      <ol>
        <li>Tab <i>Overlays</i> → bei <i>Roulette</i> auf <b>Installieren</b>. Wer „Alle Overlays zusammen“ nutzt, hat es damit schon in OBS.</li>
        <li>Unter <b>Einstellungen</b> trägst du die Felder ein: Text, Bild, Farbe und auf Wunsch eine Action, die läuft, wenn das Feld gezogen wird. <b>Größe</b> macht ein Feld breiter, <b>Anzahl</b> setzt es mehrfach auf das Rad. Beides erhöht die Chance, sie steht daneben.</li>
        <li>Starten: Chatbefehl ${c('!roulette')} (anfangs nur für Mods, änderbar im Tab <i>Befehle</i>), eine <b>Kanalpunkte-Belohnung</b>, <b>automatisch</b> alle paar Minuten oder der Knopf <b>Speichern und jetzt drehen</b>.</li>
      </ol>
      <h3>Mehrere Räder</h3>
      <p>Mit <b>+ Rad</b> legst du weitere Räder an. Jedes hat eigene Felder, einen eigenen Chatbefehl, eine eigene Belohnung und eine eigene Automatik. ${c('!roulette Name')} dreht ein Rad nach Namen. Ein Feld kann auch ein anderes Rad starten, das dann direkt danach dreht.</p>
      <p>Aus einer eigenen Action: Argument ${c('rad')} auf den Namen des Rads setzen, dann die Action <i>Roulette</i> starten.</p>
      <p>In der Action des Feldes stehen ${c('%rad%')}, ${c('%feld%')}, ${c('%feldNummer%')} und bei Befehl oder Belohnung ${c('%user%')} bereit.</p>
      ${tipp('Mehrere Starts laufen nacheinander. <b>▶ In OBS testen</b> dreht nur das Rad, ohne Chatnachricht und ohne Action.')}` },

    { id: 'spielautomat', gruppe: 'Overlays & Sounds', titel: 'Spielautomat', text: `
      <p>Ein animierter Spielautomat für den Chat. Zuschauer setzen ihre Punkte, der Automat fährt ins Bild, dreht und verschwindet wieder.</p>
      <ol>
        <li>Tab <i>Overlays</i> → bei <i>Spielautomat</i> auf <b>Installieren</b>. Wer „Alle Overlays zusammen“ nutzt, hat ihn damit schon in OBS.</li>
        <li>Unter <b>Einstellungen</b> stellst du alles ein: Einsätze, Bilder, Gewinne, Farben, Texte, Töne, Tempo, Größe und Platz.</li>
        <li><b>Speichern und Proberunde in OBS</b> zeigt eine Runde ohne Punkte und ohne Chatnachricht.</li>
      </ol>
      ${tabelle(['Im Chat', 'Was passiert'], [[c('!slot 50'), 'setzt 50 Punkte'], [c('!slot alles'), 'setzt alle Punkte, höchstens den größten Einsatz'], [c('!slot'), 'erklärt, wie es geht']])}
      <p>Drei gleiche Bilder bringen das eingestellte Vielfache des Einsatzes, bei zwei gleichen kommt der Einsatz zurück. Der Server lost aus und bucht sofort, das Bild zeigt das Ergebnis nur an. Mehrere Spieler kommen nacheinander dran.</p>
      <h3>Keine Punkte für Geld</h3>
      <p>Solange der Automat eingeschaltet ist, gibt es für Abos, Bits und Spenden keine Punkte, und die Felder dafür fehlen in den Einstellungen der Punkte. Einsätze sollen sich nicht mit Geld kaufen lassen. Schaltest du die Action <i>Spielautomat</i> aus oder entfernst das Overlay, gelten deine alten Werte wieder.</p>
      <h3>In Actions</h3>
      <p>Jedes Bild kann bei drei gleichen eine Action starten. Darin stehen ${c('%user%')}, ${c('%slotEinsatz%')}, ${c('%slotGewinn%')}, ${c('%slotMal%')} und ${c('%slotStand%')} bereit.</p>
      ${tipp('Unter den Symbolen steht, wie viel Prozent der Einsätze auf lange Sicht zurückkommen. Bei mehr als 100 % werden die Punkte immer mehr.')}` },

    { id: 'subathon', gruppe: 'Overlays & Sounds', titel: 'Subathon', text: `
      <p>Der Subathon-Timer aus dem Subathon-Tool läuft direkt im Server, ganz ohne das Windows-Programm.</p>
      <ol>
        <li>Tab <i>Overlays</i> → <i>Subathon</i> → <b>Installieren</b>. Dabei entsteht die Action <i>Subathon Bus</i>.</li>
        <li>Den Timer zeigt der gemeinsame OBS-Link unter „Alle Overlays zusammen“ (dort auch anordnen). Er muss in OBS laufen, weil er die Zeit zählt.</li>
        <li><b>⏱ Steuerung</b> öffnet das Dock im Browser. Mit <b>Dock-Adresse für OBS</b> im Menü ⋯ holst du es als Dock in OBS (<i>Docks → Benutzerdefinierte Browser-Docks</i>).</li>
      </ol>
      <p>Subs, Gift Subs, Bits und auf Wunsch Follows und Raids verlängern den Timer. Im Chat steuern Mods mit ${c('!sa start')}, ${c('!sa pause')}, ${c('!sa add 10m')}, ${c('!sa set 2h')}, ${c('!sa happy 2 30m')} usw.</p>
      ${tipp('Den Timer nur einmal in OBS verwenden. Die Vorschau im Overlays-Tab zeigt nur eine Beispielzeit und zählt nicht mit.')}` },

    { id: 'multistream', gruppe: 'Overlays & Sounds', titel: 'Multistream', text: `
      <p>OBS schickt <b>einen</b> Stream mit mehreren Tonspuren an den Server. Der leitet ihn ohne neu zu kodieren an Twitch, YouTube, Kick oder andere Ziele weiter, und pro Ziel wählst du die Tonspur. Typisch: YouTube bekommt Spur 2 ohne Musik, damit das VOD keine Urheberrechts-Probleme hat.</p>
      <ol>
        <li>Tab <i>Multistream → Ziele</i>: bei jedem Ziel den <b>Stream-Key</b> eintragen und die <b>Tonspur</b> wählen. Twitch, YouTube und Kick sind vorbereitet. Prüfe bei Kick die Server-Adresse im Kick-Dashboard.</li>
        <li><b>Multistream eingeschaltet</b> anhaken und speichern.</li>
        <li>Unter <i>OBS einrichten</i> das <b>OBS-Plugin herunterladen</b> (Installer), bei geschlossenem OBS ausführen und OBS neu starten. Wenn OBS mit dem Server verbunden ist, unter <i>Ziele</i> noch einmal speichern: das Plugin bekommt Adresse und Tonspuren vom Server. In OBS unter <i>Bearbeiten → Erweiterte Audioeigenschaften</i> festlegen, welche Quelle auf welcher Spur liegt.</li>
        <li>Oben im Tab <b>Multistream starten</b> (oder in OBS: <i>Werkzeuge → Simulat-Streamer Multistream starten/stoppen</i>, Hotkey, oder zusammen mit „Stream starten“, wenn angehakt). Oben steht dann „live“, wie viele Tonspuren ankommen, und bei jedem Ziel sein Zustand.</li>
        <li><b>Testen:</b> im Dock in OBS „Test: nur bis zum Server senden“ (oder im Tab „Test“). Der Server zeigt dann, welches Bild ankommt und wie laut jede Tonspur ist, und sendet nichts an die Plattformen.</li>
        <li><b>Titel, Spiel und Tags</b> unter <i>Titel und Spiel</i> eintragen und „Für alle übernehmen“. Twitch geht über die normale Twitch-Anmeldung, YouTube und Kick verbindest du einmalig unter „YouTube und Kick verbinden“ (mit Schritt-für-Schritt-Anleitung). OBS-Dock und Stream Deck setzen YouTube und Kick nur, wenn das Ziel in der Liste eingeschaltet ist.</li>
        <li><b>Checkliste:</b> Ist vor dem Start noch etwas offen, erscheint deine ${link('checkliste', 'Checkliste')}.</li>
        <li><b>Dock in OBS:</b> unter <i>Docks → Simulat-Streamer Multistream</i> einschalten. Dort siehst du Live-Zeit, Bitrate, Tonspuren und die Ziele und hast einen Start/Stopp-Knopf. Im Reiter <i>Chat</i> liest du Twitch, YouTube und Kick zusammen und schreibst zurück. Brauchst du ihn nicht, schalte ihn im Reiter <i>Einstellungen</i> aus.</li>
        <li>Für das Stream Deck: eine Action mit dem Schritt <i>Funktion aufrufen → Multistream starten</i> (bzw. <i>Multistream beenden</i>) anlegen.</li>
      </ol>
      <h3>Ohne Plugin</h3>
      <p>OBS kann auch wie an eine Plattform senden. Unter <i>Multistream → OBS einrichten</i> steht dafür eine Adresse. Trage sie in OBS unter <i>Einstellungen → Stream → Benutzerdefiniert</i> bei <i>Server</i> ein und lass den Streamschlüssel leer. <b>Stream starten</b> geht dann sofort auf allen eingeschalteten Zielen live. Der Stream kommt verschlüsselt an, aber nur mit Tonspur 1.</p>
      ${tabelle(['Wichtig', ''], [
        ['Upload', 'Läuft der Server zu Hause, geht jedes Ziel einzeln über deine Leitung: Bitrate × Anzahl Ziele. Bei 6000 Kbps und 3 Zielen also etwa 18 Mbit/s Upload.'],
        ['Port', 'Der SRT-Eingang nutzt UDP-Port 9000 (pro Benutzer ein eigener Port 9000–9009). In der mitgelieferten docker-compose.yml ist er freigegeben. Nicht ins Internet freigeben.'],
        ['Verschlüsselung', 'Das OBS-Plugin sendet Bild und Ton verschlüsselt an den Server. Das Passwort erzeugt der Server und schickt es dem Plugin. Abschalten kannst du das unter <i>Übertragung</i>. Nicht verschlüsselt ist nur RTMP mit Streamschlüssel.'],
        ['Twitch-VOD-Spur', 'Nur bei Twitch: Unter <i>VOD-Spur</i> wählst du eine zweite Tonspur, die Twitch ins VOD speichert. Zuschauer hören live die normale Tonspur (z. B. mit Musik), das VOD bekommt die andere (ohne Musik). Das funktioniert wie „Twitch-VOD-Spur“ in OBS. OBS muss dafür beide Spuren an den Server schicken.'],
        ['Ausfälle', 'Fällt ein Ziel aus (falscher Key, Plattform weg), laufen die anderen weiter. Das Ziel versucht es alle paar Sekunden neu.'],
        ['Stream-Keys', 'werden nur auf dem Server gespeichert und nie wieder angezeigt.'],
      ])}
      <p>Actions können auf die Trigger ${c('Multistream.Started')} und ${c('Multistream.Stopped')} reagieren.</p>
      <p>Das eigene Plugin gibt es, weil OBS über „Stream starten“ nur eine Tonspur senden kann. Das Plugin schickt alle Tonspuren über eine Verbindung und benutzt den Video-Encoder aus <i>Einstellungen → Ausgabe → Streaming</i>.</p>
      ${tipp('Die Aufnahme bleibt frei, du kannst ganz normal aufnehmen.')}` },

    { id: 'checkliste', gruppe: 'Overlays & Sounds', titel: 'Checkliste', text: `
      <p>Im Tab <i>Checkliste</i> trägst du ein, was vor dem Stream zu tun ist, und hakst es ab. Startest du den Multistream in der Weboberfläche oder im Dock in OBS, erscheint sie, solange noch etwas offen ist. <b>Trotzdem starten</b> geht immer.</p>
      <p>OBS, Ziele, Titel, Twitch und Mikrofon prüft der Server selbst. Sobald der Stream läuft, sind alle Haken wieder weg, sonst nach 12 Stunden.</p>
      <p>Hotkey, Stream Deck, Actions und „Stream starten“ in OBS starten ohne Nachfrage.</p>` },

    { id: 'plattformchat', gruppe: 'Overlays & Sounds', titel: 'Chat von YouTube und Kick', text: `
      <p>Der Server liest neben Twitch auch den Chat von YouTube und Kick. Befehle, Punkte, Soundboard, Alerts und das Overlay <i>Chat</i> funktionieren dann auf allen drei Plattformen. Antworten gehen automatisch in den Chat, aus dem der Befehl kam.</p>
      <h3>YouTube</h3>
      <ol>
        <li>Tab <i>Multistream → YouTube und Kick verbinden</i>: YouTube verbinden. Mehr ist nicht nötig.</li>
        <li>Läuft ein Livestream, verbindet sich der Chat von selbst, meist innerhalb von 1 bis 3 Minuten.</li>
      </ol>
      <p>YouTube erlaubt nur eine begrenzte Zahl Abfragen am Tag. Der Server fragt in langen Streams deshalb seltener nach: Anfangs kommen Nachrichten sofort, nach etwa 2,5 Stunden mit bis zu 10 Sekunden Verzögerung, nach 4,5 Stunden auch später. Nach ungefähr 8 Stunden ist Schluss, bis sich das Kontingent morgens gegen 9 Uhr wieder füllt.</p>
      <h3>Kick</h3>
      <p>Kick schickt den Chat nur an eine Adresse, die aus dem Internet erreichbar ist. Freigegeben wird dafür nur der Webhook-Port 8092, der nur Ereignisse von Ko-fi und Kick annimmt und die öffentliche Befehlsseite zeigt, wenn du sie einschaltest. Jede Nachricht von Kick ist signiert, der Server prüft das.</p>
      <ol>
        <li>Im Tab <i>Dienste</i> die <b>Adresse für Kick und Ko-fi</b> einschalten, siehe ${link('internet', 'Aus dem Internet erreichbar')}. Steht der Server selbst im Internet, entfällt das.</li>
        <li>Auf kick.com unter <i>Einstellungen → Developer</i> deine App bearbeiten: <b>Webhooks einschalten</b>, als Adresse die eintragen, die im Tab <i>Multistream</i> bei Kick steht (mit ${c('/kick/')} in der Mitte). Dazu die Rechte zum Schreiben im Chat und zum Abonnieren von Ereignissen anhaken.</li>
        <li>Im Tab <i>Multistream</i> Kick <b>neu verbinden</b> und etwas in deinen Kick-Chat schreiben. Dort steht dann „Chat kommt an“.</li>
      </ol>
      <p>In den Kick-Chat <i>schreiben</i> geht auch ohne Webhook. Die Nachrichten kommen vom Bot deiner Kick-App. Hat die App keinen Bot, schreibt der Server mit deinem eigenen Kick-Konto. Einen Bot legst du auf kick.com unter <i>Einstellungen → Developer</i> beim Bearbeiten der App an.</p>
      <h3>Gut zu wissen</h3>
      ${tabelle(['Thema', ''], [
        ['Befehle', 'gelten überall. Im Tab <i>Befehle</i> kannst du bei jedem Befehl einzelne Plattformen abhaken. In Actions steht in ' + c('%commandSource%') + ', woher er kam.'],
        ['Punkte', 'werden pro Plattform getrennt gezählt. Namen auf YouTube und Kick bekommen in ' + c('%userName%') + ' den Zusatz ' + c('@youtube') + ' oder ' + c('@kick') + ', damit niemand mit dem Namen eines anderen dessen Punkte ausgibt. Für Texte im Chat nimmst du ' + c('%user%') + '.'],
        ['Rechte', 'Moderatoren und Abonnenten bzw. Kanalmitglieder werden auf allen Plattformen erkannt, VIPs auf Twitch und Kick.'],
        ['Alerts', 'Follows, Subs und Gift-Subs von Kick sowie Mitgliedschaften und Super Chats von YouTube lösen die passenden Alerts aus. Neue YouTube-Abonnenten meldet YouTube nicht.'],
      ])}
      <p>In Actions: ${c('youtube.sendMessage')}, ${c('kick.sendMessage')} und ${c('chat.sendMessage')} (alle Plattformen), im Skript ${c('CPH.SendMessageToAll(text)')}.</p>` },

    { id: 'streamplan', gruppe: 'Community', titel: 'Streamplan', text: `
      <p>Der Tab <i>Streamplan</i> zeigt den Zeitplan deines Twitch-Kanals und ändert ihn direkt dort. Was du im Creator Dashboard einträgst, steht auch hier.</p>
      <ul>
        <li><b>Neuer Termin:</b> Jede Woche wiederholen, auch an mehreren Wochentagen auf einmal, oder nur einmalig. Einmalige Termine erlaubt Twitch nur Affiliates und Partnern.</li>
        <li><b>Bearbeiten:</b> Bei einem wöchentlichen Termin gilt die Änderung für alle Wochen. Verschiebst du ihn, legt der Server ihn neu an, weil Twitch das Verschieben nicht erlaubt. Eine Absage für die nächste Woche musst du dann neu eintragen.</li>
        <li><b>Absagen:</b> Der Termin bleibt sichtbar und ist als abgesagt markiert. Bei einem wöchentlichen Termin geht das nur für den nächsten.</li>
        <li><b>Löschen:</b> Entfernt den Termin, bei einem wöchentlichen in allen Wochen.</li>
        <li><b>Pause eintragen:</b> Für Urlaub oder Krankheit. Die Termine bleiben erhalten.</li>
      </ul>
      <p>Die Uhrzeiten gelten in der Zeitzone deines Browsers. Der Plan gilt nur für Twitch, nicht für YouTube und Kick.</p>
      <p>Der Info-Bot der ${link('offline', 'Offline-Tools')} nennt mit ${c('{naechster}')} den nächsten Termin aus diesem Plan. In Actions gibt es dafür ${c('twitch.schedule')} und die Funktionen, die mit diesem Namen beginnen.</p>
      ${tipp('Nach dem Update den Kanal in der Übersicht einmal neu anmelden, damit das Recht „Streamplan verwalten“ dazukommt.')}` },

    { id: 'aktivitaeten', gruppe: 'Community', titel: 'Aktivitäten', text: `
      <p>Der Tab <i>Aktivitäten</i> listet auf, was deine Zuschauer tun: folgen, abonnieren, Subs verschenken, Kanalpunkte einlösen, Bits schicken, spenden und raiden. Neues erscheint sofort oben, und die Liste bleibt auch nach einem Neustart erhalten.</p>
      <ul>
        <li><b>Zeige:</b> Klick an, was dich interessiert, auch mehreres zugleich. Die Zahl daneben sagt, wie viele Einträge es gibt. <i>Alles</i> hebt die Auswahl auf.</li>
        <li><b>Von:</b> nur bestimmte Plattformen oder Spendendienste.</li>
        <li><b>Suche:</b> findet Namen, Belohnungen und mitgeschickte Nachrichten.</li>
        <li><b>Zeitraum:</b> zum Beispiel nur seit dem letzten Streamstart.</li>
      </ul>
      <p>Die Auswahl merkt sich dein Browser. Gespeichert werden die letzten 20.000 Einträge, und zwar ab dem Update, das diese Liste mitgebracht hat. Was in der Zeit passiert, in der der Server aus ist, fehlt.</p>
      <p>Von Twitch kommen nur Belohnungen, die du selbst angelegt hast. Die eingebauten wie „Nachricht hervorheben“ stehen nicht in der Liste.</p>
      ${tipp('Test-Ereignisse aus der Übersicht sind mit „Test“ markiert. Du kannst sie ausblenden oder löschen.')}` },

    { id: 'vorlesen', gruppe: 'Community', titel: 'Vorlesen', text: `
      <p>Der Server liest dir vor, was im Chat oder bei Follows, Abos, Spenden, Bits und Kanalpunkten passiert. Hören kannst das nur du, nicht deine Zuschauer. Die Seite <i>Vorlesen</i> findest du oben neben <i>Aktivitäten</i>.</p>
      <h3>Einrichten</h3>
      <ol class="wiki-schritte">
        <li>Unter <i>Stimme</i> eine Stimme wählen und auf <b>Stimme installieren</b> klicken. Mit <b>Hier anhören</b> hörst du sie sofort.</li>
        <li>Unter <i>Wo du es hörst</i> auf <b>In OBS einrichten</b>. Der Server legt in jeder Szene eine unsichtbare Quelle an und stellt sie auf „Nur Monitor“: OBS spielt sie dir vor, schickt sie aber nicht in den Stream.</li>
        <li>Mit <b>Testen</b> prüfen und oben <b>Ganzer Chat</b> oder <b>Nur Ereignisse</b> wählen.</li>
      </ol>
      <h3>Damit es wirklich nur du hörst</h3>
      <p>Nimmt OBS auch den Ton deines Rechners auf (Desktop-Audio), kann das Vorlesen darüber doch in den Stream geraten. Stell dann in OBS unter Einstellungen → Audio → Erweitert als Monitoring-Gerät ein anderes Gerät ein, zum Beispiel deine Kopfhörer. Ganz sicher ist die Vorlese-Seite auf dem Handy oder Tablet.</p>
      <h3>Was nicht vorgelesen wird</h3>
      <p>Befehle mit !, Emotes und Emojis, Nachrichten von Bots auf deiner Liste und alles, was der Chat-Schutz entfernt. Statt einer Adresse sagt die Stimme „Link“. Ist im Chat sehr viel los, fallen Nachrichten weg, die älter als 45 Sekunden sind. Ereignisse kommen immer dran.</p>
      <h3>Schnell umschalten</h3>
      <p>Im Schritt <i>Overlay-Aktion</i> und auf dem Stream Deck gibt es das Modul <i>Vorlesen</i>: zwischen Chat und Ereignissen wechseln, ausschalten, die laufende Ansage abbrechen oder einen eigenen Text vorlesen.</p>
      ${tipp('Neue Szene in OBS angelegt? Dann öffne die Seite <i>Vorlesen</i> noch einmal. Sie zeigt, wo die Quelle fehlt, und legt sie auf Knopfdruck an.')}` },

    { id: 'auswertung', gruppe: 'Community', titel: 'Auswertung', text: `
      <p>Der Tab <i>Auswertung</i> zeigt, wie dein Stream gerade läuft, zusammengezählt über Twitch, YouTube und Kick. Er startet und endet von selbst mit dem Stream und aktualisiert sich laufend.</p>
      <ul>
        <li><b>Titel und Kategorie:</b> Bei jedem Wechsel beginnt ein neuer Abschnitt. Die Tabelle zeigt für jeden, wie viele zugeschaut haben, wie viel im Chat los war und wie viele Follower und Subs dazukamen.</li>
        <li><b>Verläufe:</b> Zuschauer und Chat Minute für Minute. Fahr mit der Maus darüber, um die Werte zu sehen.</li>
        <li><b>Kategorien im Vergleich:</b> welche Kategorie über alle gespeicherten Streams wie gut lief.</li>
        <li><b>Entfolgt:</b> wer dir bei Twitch nicht mehr folgt und seit wann die Person dabei war. Beim ersten Vergleich merkt sich der Server nur deine Follower, ab dann fällt auf, wer fehlt. Das geht nur bei Twitch: YouTube zeigt nur Abonnenten, die ihr Abo öffentlich machen, und Kick gibt keine Liste heraus.</li>
        <li><b>Gespeicherte Streams:</b> Die letzten 100 bleiben gespeichert. Du kannst sie ansehen und löschen.</li>
      </ul>
      <p>Twitch und Kick werden jede Minute gefragt, YouTube alle drei Minuten, weil Google die Abfragen begrenzt. YouTube und Kick zählen mit, wenn sie im Tab <i>Multistream</i> verbunden sind. Titel und Kategorie kommen von Twitch, ohne Twitch von Kick oder YouTube.</p>
      <p>„Zum ersten Mal im Chat“ heißt: Der Server hat den Namen vorher noch nie gesehen.</p>
      ${tipp('Test-Ereignisse zählen während des Streams mit.')}` },

    { id: 'community', gruppe: 'Community', titel: 'Punkte', text: `
      <p>Zuschauer sammeln Punkte fürs Chatten und Zuschauen. Alles im Tab <i>Community → Punkte</i>.</p>
      <ul>
        <li><b>Standard:</b> 1 Punkt pro Nachricht (höchstens einmal pro Minute), 5 Punkte alle 5 Minuten fürs Dabeisein, nur während des Streams.</li>
        <li><b>Boni</b> für Follow, Abo, verschenkte Abos, Bits (pro 100) und Raids. Ist der Spielautomat eingeschaltet, nur für Follow und Raids.</li>
        <li>Unter <i>Einstellungen</i> kannst du alles ändern, auch den Namen (z. B. „Kekse“).</li>
      </ul>
      <h3>Im Chat</h3>
      ${tabelle(['Befehl', 'Antwort'], [[c('!punkte'), 'eigene Punkte, Platz und Zuschauzeit'], [c('!punkte name'), 'die von jemand anderem'], [c('!top'), 'die Bestenliste']])}
      <h3>In Actions</h3>
      <p>Funktionen ${c('points.add')}, ${c('points.get')}, ${c('points.set')}, ${c('points.top')} oder im Skript:</p>
      ${block('// Kanalpunkte-Belohnung „100 Kekse kaufen“\nfunction execute() {\n  const neu = CPH.AddPoints(args.userName, 100);\n  CPH.SendMessage(args.user + " hat jetzt " + neu + " Kekse");\n  return true;\n}')}
      ${tipp('Die Zuschauzeit kommt aus der Zuschauerliste von Twitch. Ohne sie zählt, wer in den letzten 15 Minuten geschrieben hat.')}` },

    { id: 'zitate', gruppe: 'Community', titel: 'Zitate', text: `
      <p>Lustige Sprüche aus dem Stream sammeln. Verwaltet im Tab <i>Befehle → Zitate</i>.</p>
      ${tabelle(['Im Chat', 'Was passiert'], [
        [c('!zitat'), 'zufälliges Zitat'], [c('!zitat 12'), 'Zitat Nummer 12'], [c('!zitat Pizza'), 'zufälliges Zitat mit „Pizza“'],
        [c('!zitat add Das war Absicht! - Anna'), 'speichert ein Zitat von Anna (ohne „- Name“: von dir)'], [c('!zitat del 12'), 'löscht Nummer 12'],
      ])}
      <p>Wer hinzufügen und löschen darf, stellst du in den Einstellungen ein (Standard: Moderatoren). Das aktuelle Spiel wird automatisch mitgespeichert.</p>
      <p>In Actions: ${c('quotes.format')} liefert ein fertiges Zitat als Text, im Skript ${c('CPH.GetRandomQuote()')} und ${c('CPH.AddQuote(text, autor)')}.</p>` },

    { id: 'discord', gruppe: 'Community', titel: 'Discord', text: `
      <h3>Webhook anlegen</h3>
      <ol class="wiki-schritte">
        <li>In Discord: Kanal bearbeiten → <i>Integrationen</i> → <i>Webhooks</i> → <i>Neuer Webhook</i> → <i>Webhook-URL kopieren</i>.</li>
        <li>Tab <i>Community → Discord</i> → <i>+ Webhook hinzufügen</i>, Namen vergeben (z. B. „Ankündigungen“) und URL einfügen.</li>
        <li><i>Test</i> schickt eine Probenachricht.</li>
      </ol>
      <h3>Live-Meldung</h3>
      <p>Anhaken, und beim Streamstart geht automatisch eine Nachricht mit Karte (Titel, Spiel, Vorschaubild) raus. Höchstens einmal in 30 Minuten, falls der Stream kurz abbricht. Platzhalter im Text: ${c('{name}')} ${c('{titel}')} ${c('{spiel}')} ${c('{url}')} ${c('{login}')}.</p>
      <p>Mit <i>Nach dem Stream auf „vorbei“ ändern</i> wird dieselbe Nachricht 3 Minuten nach Streamende umgeschrieben: grauer Rahmen, kein Vorschaubild, Dauer des Streams (${c('{dauer}')}). Kommt der Stream innerhalb von 30 Minuten zurück, wird sie wieder auf „live“ gesetzt.</p>
      <h3>Aus Actions</h3>
      <p>Funktion ${c('discord.send')} mit ${c('webhook')} = Name des Webhooks und ${c('content')}, optional mit Karte (${c('title')}, ${c('description')}, ${c('image')}, ${c('color')}). Im Skript: ${c('CPH.DiscordPostTextToWebhook("Ankündigungen", "Text")')}.</p>
      <p>Eingesetzter Zuschauertext kann ${c('@everyone')} und ${c('@here')} nicht auslösen. Schreibst du es selbst in den Text der Action oder ins Skript, wird gepingt.</p>
      ${tipp('Die Webhook-URL ist wie ein Passwort: Wer sie hat, kann in deinen Kanal schreiben.')}
      <h3>Meldungen</h3>
      <p>Tab <i>Community → Meldungen</i>: einen Text (optional mit Karte aus Titel, Beschreibung, Link und Bild) an mehrere Ziele gleichzeitig schicken, also an Webhooks und, mit verbundenem Bot, an Kanäle. Sofort oder zu einer Uhrzeit, mit Vorlagen und Verlauf. Aus Actions geht das mit ${c('meldungen.senden')} und ${c('ziele')} = Liste wie ${c('["webhook:Ankündigungen", "bot:123456789"]')}. Weitere Plattformen kommen hier später als Ziele dazu.</p>
      <h3>Discord-Bot</h3>
      <p>Webhooks können nur schreiben. Ein eigener Bot kann zusätzlich mitlesen, Rollen vergeben und Slash-Befehle anbieten. Anleitung im Tab <i>Community → Discord</i> unter „So legst du den Bot an“. Der Bot verbindet sich von deinem Server nach draußen, es muss kein Port offen sein.</p>
      ${tabelle(['Trigger', 'Argumente'], [
        ['Discord: Nachricht ' + c('Discord.Message'), [c('message'), c('user'), c('userName'), c('userId'), c('channelName'), c('channelId'), c('messageId'), c('attachments'), c('isBot')].join(' ')],
        ['Discord: neues Mitglied ' + c('Discord.MemberJoin'), [c('user'), c('userName'), c('userId'), c('userAvatar')].join(' ')],
        ['Discord: Mitglied gegangen ' + c('Discord.MemberLeave'), [c('user'), c('userName'), c('userId')].join(' ')],
        ['Discord: Slash-Befehl ' + c('Discord.SlashCommand'), [c('command'), c('input'), c('user'), c('userId'), c('channelName')].join(' ')],
      ])}
      <p>Funktionen: ${c('discord.botSend')} (Kanal per Name oder ID, Text und/oder Karte, Ergebnis ${c('messageId')}), ${c('discord.botEdit')}, ${c('discord.botDelete')}, ${c('discord.react')}, ${c('discord.addRole')} und ${c('discord.removeRole')} (Nutzer und Rolle per Name oder ID).</p>
      ${block('Trigger: Discord: neues Mitglied\nDiscord: als Bot schreiben  Kanal = willkommen  Inhalt = Hallo <@%userId%>, schön dass du da bist!\nDiscord: Rolle vergeben  Nutzer = %userId%  Rolle = Neu')}
      ${tipp('Rollen vergeben geht nur für Rollen, die in der Rollenliste des Servers unter der Rolle des Bots stehen.')}` },

    { id: 'gruppen', gruppe: 'Community', titel: 'Nutzergruppen', text: `
      <p>Gruppen sind Listen von Zuschauern, z. B. „Stammzuschauer“, „Mitspieler“ oder „kein Shoutout“. Tab <i>Community → Nutzergruppen</i>.</p>
      <p>Beim Hinzufügen zeigt das Feld eine Auswahlliste mit Suche über alle Zuschauer, die der Server aus dem Chat kennt (die zuletzt aktiven zuerst). Mit den Pfeiltasten wählen und Enter drücken. Wer noch nie geschrieben hat, kann trotzdem per Login-Name eingetragen werden.</p>
      <p>Abfragen in Actions mit der Funktion ${c('groups.has')} (Ergebnis in ein Argument, dann <i>Wenn … ist gleich true</i>) oder im Skript:</p>
      ${block('function execute() {\n  if (CPH.UserInGroup(args.userName, "Stammzuschauer")) {\n    CPH.SendMessage("Willkommen zurück, " + args.user + " ❤");\n  }\n  return true;\n}')}
      <p>Nutzer aufnehmen geht auch per Action, z. B. als Kanalpunkte-Belohnung: ${c('CPH.AddUserToGroup(args.userName, "Mitspieler")')}.</p>` },

    { id: 'spenden', gruppe: 'Community', titel: 'Spenden', text: `
      <p>Spenden über <b>StreamElements</b>, <b>Streamlabs</b>, <b>Ko-fi</b> und <b>PayPal</b> lösen eigene Trigger aus und erscheinen im Alert-Overlay als Alert „Spende“. Eingerichtet wird alles unter <i>Dienste → Spenden → Einrichten</i>.</p>
      <h3>StreamElements</h3>
      <ol class="wiki-schritte">
        <li>Auf <a href="https://streamelements.com/dashboard" target="_blank" rel="noopener">streamelements.com</a> anmelden → oben rechts Profilbild → <i>Channel</i> (Kanal) → <i>Show secrets</i> → <b>JWT Token</b> kopieren.</li>
        <li>In der Weboberfläche bei StreamElements auf <i>Einrichten</i>, Token einfügen, speichern. Nach ein paar Sekunden steht dort „verbunden“.</li>
      </ol>
      <h3>Streamlabs</h3>
      <ol class="wiki-schritte">
        <li>Auf <a href="https://streamlabs.com/dashboard#/settings/api-settings" target="_blank" rel="noopener">streamlabs.com → Einstellungen → API-Einstellungen</a> → <i>API Tokens</i> → <b>Your Socket API Token</b> kopieren.</li>
        <li>Bei Streamlabs auf <i>Einrichten</i>, Token einfügen, speichern.</li>
      </ol>
      ${tipp('StreamElements und Streamlabs verbindet der Server von sich aus. Dafür muss nichts im Router freigegeben werden.')}
      <h3>Ko-fi</h3>
      <p>Ko-fi meldet Spenden per <b>Webhook</b>: Ko-fi ruft eine Adresse bei dir auf. Dafür muss der Server aus dem Internet erreichbar sein, aber <b>nur</b> der Webhook-Port <b>8092</b>. Dort gibt es nur die Adressen für Ko-fi und Kick und, wenn eingeschaltet, die öffentliche Befehlsseite und die Spendenseite; Weboberfläche und Overlays bleiben im Heimnetz.</p>
      <ol class="wiki-schritte">
        <li>Auf Ko-fi: <i>Settings → More → API</i> → <i>Advanced</i> öffnen und den <b>Verification Token</b> kopieren.</li>
        <li>Bei Ko-fi auf <i>Einrichten</i>, Token einfügen, speichern. Dort steht auch der geheime Pfad, z. B. ${c('/kofi/abc123…')}.</li>
        <li>Im Tab <i>Dienste</i> die <b>Adresse für Kick und Ko-fi</b> einschalten, siehe ${link('internet', 'Aus dem Internet erreichbar')}. Ein Cloudflare-Tunnel oder eine Portfreigabe auf Port 8092 geht auch.</li>
        <li>Bei Ko-fi wieder auf <i>Einstellen</i>: Dort steht jetzt die ganze Adresse. In Ko-fi bei <i>Webhook URL</i> eintragen und speichern, dann <i>Send single tip test</i> klicken. Im Live-Log erscheint ${c('Kofi.Donation')}.</li>
        <li>Kommt nichts an? Öffne die ganze Adresse im Browser am Handy ohne WLAN: Dort steht, ob sie stimmt. Auf der Karte <b>Ko-fi</b> im Tab <i>Dienste</i> steht, was zuletzt ankam und warum etwas abgelehnt wurde.</li>
      </ol>
      ${tipp('Wird der Pfad bekannt, erzeugst du unter „Einrichten“ einfach einen neuen. Ohne den richtigen Verification Token nimmt der Server ohnehin nichts an.')}
      <h3>PayPal</h3>
      <p>Das Geld geht direkt auf dein PayPal-Konto, ohne Dienst dazwischen. Du brauchst ein <b>Geschäftskonto</b> bei PayPal, die Gebühren von PayPal gelten wie sonst auch. Einen vorhandenen PayPal.Me-Link oder Spenden-Button kann der Server nicht überwachen, denn PayPal zeigt solche Zahlungen Programmen erst bis zu drei Stunden später. Deshalb erzeugt der Server für jede Spende einen eigenen Link.</p>
      <ol class="wiki-schritte">
        <li>Auf <a href="https://developer.paypal.com/dashboard/applications/live" target="_blank" rel="noopener">developer.paypal.com</a> mit dem Geschäftskonto anmelden, <i>Apps &amp; Credentials</i> öffnen, oben auf <b>Live</b> stellen und <i>Create App</i> klicken.</li>
        <li><b>Client ID</b> und <b>Secret</b> kopieren und bei PayPal unter <i>Dienste → Einrichten</i> einfügen. Nach ein paar Sekunden steht dort „verbunden“.</li>
        <li>Zuschauer schreiben im Chat zum Beispiel ${c('!spende 5 Weiter so!')} und bekommen einen Link zu PayPal. Das geht ohne Adresse aus dem Internet.</li>
        <li>Für das Twitch-Panel gibt es zusätzlich eine <b>Spendenseite</b> mit Name, Betrag und Nachricht. Sie braucht eine Adresse aus dem Internet, siehe ${link('internet', 'Aus dem Internet erreichbar')}.</li>
      </ol>
      <p>Sobald die Spende bei PayPal bestätigt ist, zieht der Server sie ein und löst den Trigger aus. Läuft er gerade nicht, wird nichts abgebucht. Startet er innerhalb von etwa drei Stunden wieder, holt er die Spende nach.</p>
      ${tipp('Zum Ausprobieren ohne echtes Geld: oben auf „Sandbox“ statt „Live“ stellen, die Zugangsdaten von dort nehmen und den Testmodus einschalten.')}
      <h3>Trigger und Argumente</h3>
      ${tabelle(['Trigger', 'Eigene Argumente'], [
        ['PayPal: Spende ' + c('PayPal.Donation'), [c('from'), c('donationAmount'), c('donationId'), c('transactionId'), c('platform')].join(' ')],
        ['StreamElements: Tip ' + c('StreamElements.Tip'), [c('tipUsername'), c('tipAmount'), c('tipCurrency'), c('tipMessage'), c('tipId')].join(' ')],
        ['Streamlabs: Spende ' + c('Streamlabs.Donation'), [c('donationFrom'), c('donationAmount'), c('donationCurrency'), c('donationFormattedAmount'), c('donationMessage')].join(' ')],
        ['Ko-fi ' + c('Kofi.Donation') + ' ' + c('Kofi.Subscription') + ' ' + c('Kofi.Resubscription') + ' ' + c('Kofi.ShopOrder') + ' ' + c('Kofi.Commission'), [c('from'), c('amount'), c('currency'), c('message'), c('isPublic'), c('tier'), c('itemCount'), c('messageId')].join(' ')],
      ])}
      <p>Zusätzlich haben <b>alle</b> Spenden dieselben Argumente: ${c('%user%')}, ${c('%amount%')}, ${c('%currency%')}, ${c('%formattedAmount%')} (z. B. „5,00 €“), ${c('%message%')} und ${c('%provider%')}. So reicht eine Action für alle Dienste:</p>
      ${block('Trigger: StreamElements: Tip, Streamlabs: Spende, Ko-fi: Spende, PayPal: Spende\nChatnachricht: Vielen Dank für %formattedAmount%, %user%! 💛')}
      <p>Private Ko-fi-Nachrichten (nicht öffentlich) werden nicht weitergegeben. Zum Testen: <i>Übersicht → Test-Ereignis</i>, unten bei „Spenden“.</p>
      <p>Punkte für Spenden stellst du unter ${link('community', 'Punkte')} → Einstellungen ein („Bonus pro 1 € Spende“).</p>` },

    // Server
    { id: 'warteschlangen', gruppe: 'Server', titel: 'Warteschlangen und Verlauf', text: `
      <h3>Action-Verlauf</h3>
      <p>Unter <i>Live-Log → Action-Verlauf</i> steht jeder Lauf der letzten Zeit: wann, wodurch ausgelöst, wie lange und ob es geklappt hat. Bei einem Fehler steht dabei, <b>in welchem Schritt</b> er passiert ist, z. B. ${c('Schritt 3 (Chatnachricht): …')}. Mit <i>nur Fehler</i> siehst du schnell, was schiefging. In der <i>Übersicht</i> erscheint eine rote Zahl, sobald Fehler da sind.</p>
      <p>Der Verlauf hält die letzten 300 Läufe und beginnt nach einem Neustart des Servers leer.</p>
      <h3>Warteschlangen</h3>
      <p>Trag bei mehreren Actions unter <i>Einstellungen</i> dieselbe Warteschlange ein, z. B. „Alerts“. Dann laufen sie nacheinander. Unter <i>Live-Log → Warteschlangen</i> siehst du, was gerade läuft und was wartet.</p>
      <ul>
        <li><b>Anhalten:</b> Die laufende Action läuft zu Ende, alles Weitere wartet. Praktisch in einer Pause oder bei einer Werbeunterbrechung.</li>
        <li><b>Fortsetzen:</b> Die Wartenden laufen der Reihe nach ab.</li>
        <li><b>Wartende verwerfen:</b> Alle noch nicht gestarteten Läufe fallen weg, z. B. nach einem riesigen Raid.</li>
      </ul>
      ${tipp('Das geht auch aus einer Action heraus: Funktionen ' + c('core.queuePause') + ', ' + c('core.queueResume') + ', ' + c('core.queueClear') + ' oder im Skript ' + c('CPH.PauseActionQueue("Alerts")') + '.')}
      <h3>Actions, Befehle und Timer schalten</h3>
      <p>Mit den Funktionen ${c('core.setActionEnabled')}, ${c('core.setCommandEnabled')} und ${c('core.setTimerEnabled')} (oder ${c('CPH.DisableCommand("!so")')} usw.) schaltest du Dinge per Action an und aus, z. B. Befehle nur während einer Spielrunde.</p>` },

    { id: 'doppelt', gruppe: 'Server', titel: 'Doppelte Meldungen im Chat', text: `
      <p>Unter <i>Live-Log → Doppelte Meldungen</i> prüft der Server, warum etwas mehrmals im Chat steht.</p>
      <ul>
        <li><b>Im Chat doppelt gesehen:</b> Meldungen zum selben Ereignis, z. B. zu einem Raid, und welche Action sie geschrieben hat. Steht dort <i>nicht von diesem Server</i>, schreibt ein anderes Programm mit. Die Liste beginnt nach einem Neustart leer.</li>
        <li><b>Actions, die auf dasselbe Ereignis schreiben:</b> kommt aus deinen Einstellungen, auch wenn noch nichts passiert ist.</li>
        <li><b>Befehle mit demselben Wort:</b> Ein Chatbefehl startet dann mehrere Antworten.</li>
      </ul>
      <p>Der Server schaltet nichts von selbst aus. Beim Raid schreiben oft zwei mitgelieferte Actions: <i>Alerts Chat</i> bedankt sich und <i>Shoutout</i> schickt den Link zum Kanal. Willst du nur eine davon, leere den Raid-Text in den Einstellungen des Alert-Overlays oder schalte bei <i>Shoutout</i> den Raid-Trigger aus.</p>
      ${tipp('Mit <i>Übersicht → Test-Ereignis → Raid</i> siehst du sofort, wer alles antwortet. Achtung: Die Meldungen erscheinen dabei wirklich im Chat.')}` },

    { id: 'benutzer', gruppe: 'Server', titel: 'Mehrere Benutzer', text: `
      <p>Ein Server kann mehrere Streamer bedienen. Jeder hat eigene Actions, Befehle, Timer, Variablen, Punkte, Overlays und eigene Verbindungen zu Twitch und OBS.</p>
      <ol class="wiki-schritte">
        <li>Als Admin: Tab <i>Benutzer</i> → <i>+ Neuer Benutzer</i>, Name und Passwort vergeben.</li>
        <li>Der neue Benutzer meldet sich an, verbindet Twitch und OBS und installiert seine Overlays.</li>
        <li>Jeder Benutzer bekommt ein zufälliges <b>WebSocket-Passwort</b>. Unter <i>Übersicht → Mein Konto</i> lässt es sich ändern, jedes Passwort darf nur einmal vorkommen.</li>
      </ol>
      <p>Gelöschte Benutzer verschwinden aus der Liste, ihre Daten bleiben auf dem Server liegen. Ein neuer Benutzer mit demselben Namen fängt trotzdem leer an.</p>
      <h3>Zweiter Faktor</h3>
      <p>Unter <i>Übersicht → Zweiter Faktor</i> schaltet jeder für sich ein, dass die Weboberfläche nach dem Passwort einen Code aus einer Authenticator-App verlangt, je Browser alle 30 Tage. Empfehlenswert ist das vor allem, wenn der Server im Internet steht.</p>
      <ul>
        <li><b>Stream Deck:</b> Das Plugin kann keinen Code eingeben. Trage dort das App-Passwort ein, das beim Einschalten angezeigt wird.</li>
        <li><b>Handy verloren:</b> auf dem Server eine leere Datei ${c('zweitfaktor-aus')} in den Ordner ${c('schluessel/')} legen und neu starten. Der zweite Faktor ist danach bei allen aus.</li>
      </ul>
      <h3>Leute, denen du nicht vertraust</h3>
      <p>Jeder Benutzer kommt nur an seine eigenen Actions, Verbindungen, Dateien und Overlays. Darum kümmert sich der Server selbst:</p>
      <ul>
        <li>Die Overlays laufen auf dem Port 8080, für den Browser getrennt von dieser Oberfläche. Ein fremdes Overlay kommt damit nicht an deine Anmeldung. Alte Adressen mit Port 8091 leitet der Server um.</li>
        <li>Skripte und Abrufe von Benutzern ohne Admin-Rechte erreichen keine Geräte in deinem Heimnetz. Braucht das jemand, z. B. für Lampen oder ein NAS, erlaubst du es unter <i>Benutzer → Bearbeiten</i>.</li>
        <li>Ohne Admin-Rechte sind höchstens 5 GB Dateien und 16 Skripte gleichzeitig möglich.</li>
        <li>Mit mehreren Benutzern braucht jeder ein WebSocket-Passwort mit mindestens 12 Zeichen. Steht unter <i>Benutzer</i> bei jemandem „ohne WS-Passwort“, können andere dessen Overlays steuern.</li>
      </ul>
      <p>Sichere außerdem OBS auf jedem PC mit einem Passwort (<i>Werkzeuge → WebSocket-Servereinstellungen</i>) und gib Admin-Rechte nur Leuten, denen du vertraust: Admins verwalten Benutzer und Updates.</p>
      <p>Steht der Server im Internet, laufen Overlays und Oberfläche unter derselben Adresse. Benutzen dort Leute mit, denen du nicht vertraust, trage in der ${c('.env')} die Zeile ${c('COMPOSE_FILE=docker-compose.yml:docker-compose.overlays.yml')} ein, öffne Port 8443 (TCP) und führe ${c('update --immer')} aus.</p>` },

    { id: 'sichern', gruppe: 'Server', titel: 'Sichern und Umziehen', text: `
      ${tipp('Beim Programm für den PC liegt alles in einem Ordner, siehe ' + link('windows', 'Programm für Windows, Mac und Linux') + '. Statt der Docker-Befehle unten beendest und startest du dort einfach das Programm.')}
      <ul>
        <li><b>Export:</b> <i>Übersicht → Sichern (Export)</i> speichert Actions, Befehle, Timer, dauerhafte Variablen, Zuschauer mit Punkten, Zitate, Nutzergruppen und die Community-Einstellungen als JSON-Datei. Tokens und Passwörter sind nicht dabei.</li>
        <li><b>Import:</b> <i>Übersicht → Einspielen (Import)</i>. Auch fertige Pakete wie ${c('scripts/areadox-overlays.json')}.</li>
        <li><b>Tägliche Sicherung:</b> Der Server sichert deine komplette Datenbank einmal am Tag (kurz nach dem Start, dann alle 24 Stunden) nach ${c('data/users/&lt;name&gt;/backups/')} und hebt 7 Tage auf. Unter <i>Übersicht → Tägliche Sicherungen</i> lädst du sie herunter oder legst sofort eine an.</li>
        <li><b>Zweiter Ort:</b> Unter <i>Übersicht → Tägliche Sicherungen → Anderen Ort einstellen (WebDAV)</i> trägst du einen WebDAV-Ordner ein, z. B. auf einem NAS. Jede Sicherung landet dann zusätzlich dort, auch dort bleiben 7 Tage.</li>
        <li><b>Nextcloud:</b> Unter <i>Übersicht → Tägliche Sicherungen → Mit Nextcloud verbinden</i> gibst du die Adresse deiner Nextcloud ein und bestätigst den Zugang im Browser. Der Ordner wird angelegt und die erste Sicherung gleich übertragen. Der Server muss die Nextcloud erreichen können; hat sie im Heimnetz kein https, schreibe http:// vor die Adresse.</li>
        <li><b>Sicherung zurückspielen:</b> Server stoppen (${c('docker compose stop')}), in ${c('data/users/&lt;name&gt;/')} die Dateien ${c('streambot.db-wal')} und ${c('streambot.db-shm')} löschen, die Sicherung als ${c('streambot.db')} dorthin kopieren, Server starten.</li>
        <li><b>Alles sichern:</b> den Ordner ${c('streambot-server/data/')} auf der VM kopieren. Darin liegen die Datenbanken aller Benutzer, die Overlays und Sounds liegen in ${c('overlay-server/overlays/')}.</li>
        <li><b>Schlüssel sichern:</b> Stream-Keys, Tokens und Passwörter stehen nur verschlüsselt in Datenbank und Sicherungen. Der Schlüssel dazu ist die Datei ${c('streambot-server/schluessel/streambot.key')}. Lade sie als Admin einmal unter <i>Übersicht → Tägliche Sicherungen → Schlüssel herunterladen</i> herunter; die geladene Datei ist mit einem eigenen Passwort geschützt. Bewahre sie an einem anderen Ort als die Sicherungen auf. Ohne sie lassen sich die Zugänge aus einer Sicherung nicht mehr lesen.</li>
        <li><b>Auf einen anderen Server umziehen:</b> ${c('data/')}, ${c('schluessel/')}, ${c('overlay-server/overlays/')} und ${c('.env')} mitnehmen.</li>
        <li><b>Schlüssel verloren?</b> Der Server startet dann nicht und nennt den Grund im Log (${c('docker compose logs streambot')}). Lege die heruntergeladene ${c('streambot-schluessel.txt')} in den Ordner ${c('schluessel/')} und führe in ${c('streambot-server/')} erst ${c('docker compose run --rm streambot streambot schluessel-wiederherstellen')} und dann ${c('docker compose up -d')} aus. Gibt es keine, lege im Ordner ${c('schluessel/')} eine leere Datei ${c('neu-anfangen')} an und starte neu: Actions, Punkte und Overlays bleiben, nur Twitch, OBS, Stream-Keys usw. musst du neu eintragen.</li>
      </ul>
      <h3>Update</h3>
      <p>Als Admin im Tab <i>Benutzer & Update</i> auf <b>Jetzt updaten</b> klicken. Du siehst dort die einzelnen Schritte und danach, was neu dabei ist. Auf der VM geht dasselbe mit dem Befehl ${c('update')}.</p>
      <p>Unter <b>Welche Versionen</b> legst du fest, ob nur stabile Versionen angeboten werden (Vorgabe) oder auch Vorabversionen. Eine Vorabversion ist zum Ausprobieren da, eine stabile gibt es erst, wenn alles passt. Das gilt auch für die Hinweise auf neue Versionen von OBS-Plugin, Stream-Deck-Plugin und Tools. Schaltest du zurück auf stabil, bleibt eine installierte Vorabversion, bis es eine neuere stabile gibt.</p>
      <p>Darunter stellst du unter <b>Automatische Updates</b> ein, ob der Server gar nicht von selbst nachsieht, nur Bescheid sagt oder Neuerungen selbst installiert, auf Wunsch nur zu einer bestimmten Uhrzeit. Solange jemand streamt oder mit OBS aufnimmt, wartet er damit. Klappt ein Update nicht, versucht er es am nächsten Tag noch einmal.</p>
      <p>Daten und Einstellungen bleiben dabei erhalten.</p>` },

    { id: 'windows', gruppe: 'Server', titel: 'Programm für Windows, Mac und Linux', text: `
      <p>Den Simulat-Streamer gibt es auch als Programm für den eigenen PC, für alle ohne Server. Er kann dasselbe wie der Server, läuft aber nur, solange der PC an ist.</p>
      ${tabelle(['System', 'So geht es'], [
        ['<a href="https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-setup.exe" target="_blank" rel="noopener">Windows 10 und 11</a>', 'Installer ausführen. Windows warnt beim ersten Mal: <i>Weitere Informationen → Trotzdem ausführen</i>.'],
        ['<a href="https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-mac.dmg" target="_blank" rel="noopener">Mac ab macOS 12</a>', 'Datei öffnen, das Programm in den Ordner <i>Programme</i> ziehen und dort starten. macOS blockiert es beim ersten Mal: auf <i>Fertig</i> klicken, dann unter <i>Systemeinstellungen → Datenschutz & Sicherheit</i> ganz unten auf <i>Dennoch öffnen</i>.'],
        ['<a href="https://github.com/areadox/simulat-streamer/releases/download/windows-programm/simulat-streamer-linux.AppImage" target="_blank" rel="noopener">Linux (64 Bit, x86)</a>', 'Datei an einen festen Platz legen, in ihren Eigenschaften <i>Ausführen erlauben</i> anhaken und starten. Danach steht es im Anwendungsmenü.'],
      ])}
      <h3>Symbol neben der Uhr</h3>
      <p>Es öffnet die Weboberfläche und hat ein Menü (Windows und Linux: Rechtsklick, Mac: oben in der Menüleiste anklicken). Zeigt dein Linux-Desktop kein Symbol an, startest du das Programm einfach noch einmal, dann öffnet sich die Weboberfläche. GNOME braucht für Symbole die Erweiterung <i>AppIndicator</i>, bei Ubuntu ist sie dabei.</p>
      ${tabelle(['Eintrag', 'Was er macht'], [
        ['Ordner mit Overlays und Sounds', 'öffnet deine Dateien (ein Unterordner pro Benutzer)'],
        ['Protokoll ansehen', 'zeigt die Meldungen des Programms, hilfreich bei Fehlern'],
        ['Mit Windows starten / Bei der Anmeldung starten', 'startet das Programm bei jeder Anmeldung, ohne den Browser zu öffnen'],
        ['Im Heimnetz erreichbar', 'normalerweise ist das Programm nur auf diesem PC erreichbar und braucht kein Passwort. Eingeschaltet kommen auch andere Geräte dran, z. B. ein zweiter Streaming-PC. Dafür vorher unter <i>Übersicht → Mein Konto</i> ein Login-Passwort setzen.'],
        ['Updates', 'öffnet den Tab <i>Benutzer & Update</i>. Installiert wird nur, wenn du es dort anklickst oder die automatischen Updates einschaltest.'],
      ])}
      <h3>Wo liegen meine Daten?</h3>
      ${tabelle(['System', 'Ordner'], [
        ['Windows', c('%LOCALAPPDATA%\\Simulat-Streamer')],
        ['Mac', c('~/Library/Application Support/Simulat-Streamer')],
        ['Linux', c('~/.local/share/Simulat-Streamer')],
      ])}
      <p>Darin sind ${c('data')} (Datenbank und Sicherungen), ${c('schluessel')} (Schlüssel für deine Zugänge), ${c('dateien')} (Overlays und Sounds) und ${c('einstellungen.env')} (Ports und Twitch-Anwendung). Für einen neuen PC das Programm beenden, den ganzen Ordner kopieren und dort installieren.</p>
      <h3>Schlüssel wiederherstellen</h3>
      <p>Die heruntergeladene ${c('streambot-schluessel.txt')} in den Ordner ${c('schluessel')} legen. Unter Windows dann im Startmenü <i>Schlüssel wiederherstellen</i> wählen, sonst das Programm im Terminal so starten: ${c('/Applications/Simulat-Streamer.app/Contents/MacOS/simulat-streamer --schluessel-wiederherstellen')} (Mac) oder ${c('./simulat-streamer-linux.AppImage --schluessel-wiederherstellen')} (Linux).</p>
      <h3>Entfernen</h3>
      <p>Windows: <i>Einstellungen → Apps</i>. Mac und Linux: <i>Bei der Anmeldung starten</i> ausschalten, das Programm beenden und löschen. Sollen auch die Daten weg, den Ordner von oben löschen.</p>
      <h3>Streamer.bot läuft auch auf dem PC</h3>
      <p>Beide benutzen Port 8080. Entweder Streamer.bot beenden oder in ${c('einstellungen.env')} die Zeile ${c('STREAMBOT_WS_PORT=8090')} eintragen, das Programm neu starten und die Overlay-Adressen in OBS neu eintragen.</p>
      <h3>Stream Deck</h3>
      <p>Im Stream-Deck-Plugin als Adresse ${c('http://127.0.0.1:8091')} eintragen. Benutzer und Passwort bleiben leer, solange du kein Login-Passwort gesetzt hast.</p>` },

    { id: 'umstieg', gruppe: 'Server', titel: 'Von Streamer.bot umsteigen', text: () => `
      <h3>Actions aus Streamer.bot übernehmen</h3>
      <ol class="wiki-schritte">
        <li>In Streamer.bot die Actions markieren (Strg+A für alle), Rechtsklick → <i>Export</i>. Befehle und Timer, die zu den Actions gehören, mit auswählen. Den Text kopieren.</li>
        <li>Hier im Tab <i>Actions</i> auf <b>Aus Streamer.bot importieren</b>, Text einfügen, <i>Prüfen</i>.</li>
        <li>Die Vorschau zeigt je Action, wie viele Schritte übernommen werden und was fehlt. Haken setzen, <i>Übernehmen</i>.</li>
      </ol>
      <p>Auch Import-Texte von Webseiten (beginnen mit ${c('U0JBRR')}) und die Datei ${c('data/actions.json')} aus dem Streamer.bot-Ordner gehen.</p>
      ${tabelle(['Was', 'Wie es übernommen wird'], [
        ['Trigger', 'Twitch, OBS, Befehle, Timer, Spenden und Code-Trigger. Feineinstellungen (z. B. Mindest-Bits) werden zum Hinweis, dafür ggf. einen Filter setzen.'],
        ['Schritte', 'Nachricht, Ankündigung, Wenn/Sonst, Schleife, Variablen, Argumente, Warten, Zufall, Gruppen, Action starten/schalten, Befehle/Timer schalten, Warteschlangen, Dateien, Sounds, URL, Zitate, Twitch-Moderation und Kanal, OBS-Szenen, Quellen, Filter, Ton, Raw.'],
        ['C#-Code', 'Wird automatisch nach JavaScript übersetzt. Geht das nicht vollständig, bleibt der Skript-Schritt <b>ausgeschaltet</b> und oben im Code steht, was noch fehlt. ' + link('skripte', 'Skripte')],
        ['Alles andere', 'Ausgeschalteter Kommentar „[Nicht übernommen] …“ mit allen Einstellungen, damit du siehst, was dort war.'],
        ['Befehle', 'Mit Aliasen, Cooldowns und Rechten (Gruppen wie „Moderators“ werden zur Rechte-Stufe). Ausgeschaltete bleiben aus.'],
        ['Warteschlangen', 'Blockierende Warteschlangen werden übernommen, parallele nicht.'],
      ])}
      ${tipp('Gibt es eine Action oder einen Befehl schon (gleicher Name), wird er übersprungen, außer du setzt in der Vorschau den Haken „überschreiben“.')}
      <h3>Was entspricht was?</h3>
      ${tabelle(['Streamer.bot', 'Hier'], [
        ['Actions, Trigger, Sub-Actions', 'gleich, im Tab <i>Actions</i>'],
        ['C#-Code', 'JavaScript, ' + c('CPH') + ' und ' + c('args') + ' wie gewohnt. ' + link('skripte', 'Skripte')],
        ['%argument%, ~global~', 'gleich. ' + link('platzhalter', 'Platzhalter')],
        ['Commands', 'Tab <i>Befehle</i>'], ['Timed Actions', 'Tab <i>Timer</i>'],
        ['WebSocket-Server (Port 8080)', 'gleich, Overlays laufen unverändert'],
        ['Punkte/Zitate-Erweiterungen', 'eingebaut. ' + link('community', 'Community')],
        ['StreamElements, Streamlabs, Ko-fi', 'gleiche Trigger und Argumente. ' + link('spenden', 'Spenden')],
        ['Sounds', 'über das Sound-Overlay. ' + link('sounds', 'Sounds')],
        ['User Groups', 'Nutzergruppen. ' + link('gruppen', 'Nutzergruppen')],
        ['YouTube, Kick, Speaker.bot …', 'noch nicht'],
      ])}` },

    { id: 'probleme', gruppe: 'Server', titel: 'Häufige Probleme', text: `
      <dl class="wiki-faq">
        <dt>Die Action läuft nicht.</dt>
        <dd>Ist die Action <i>und</i> der Trigger eingeschaltet? Passt der Filter? Im <i>Live-Log</i> siehst du, ob das Ereignis überhaupt ankommt. Mit <i>Test-Ereignis</i> prüfen.</dd>
        <dt>Im Chat kommt nichts an.</dt>
        <dd>Twitch in der <i>Übersicht</i> verbunden? Zeigt sie „Berechtigungen fehlen“, einmal <i>Kanal neu anmelden</i>.</dd>
        <dt>Das Overlay zeigt nichts.</dt>
        <dd>Adresse frisch aus dem Tab <i>Overlays</i> kopieren (nach einer Passwort-Änderung nötig). In OBS die Browserquelle mit Rechtsklick → <i>Interagieren</i> öffnen; oben steht oft der Verbindungsstatus. Ist Port 8080 von OBS aus erreichbar?</dd>
        <dt>OBS verbindet sich nicht.</dt>
        <dd>WebSocket-Server in OBS eingeschaltet? Richtige IP des Streaming-PCs? Windows-Firewall für Port 4455 im privaten Netzwerk erlauben.</dd>
        <dt>Kein Ton.</dt>
        <dd>Siehe ${link('sounds', 'Sounds')}: Sound-Overlay als Browserquelle aktiv und „Audio über OBS steuern“ an?</dd>
        <dt>Punkte werden nicht mehr.</dt>
        <dd>Standardmäßig gibt es Punkte nur während des Streams. Unter <i>Community → Punkte → Einstellungen</i> lässt sich das ändern.</dd>
        <dt>Spenden kommen nicht an.</dt>
        <dd>Im Tab <i>Dienste</i> bei „Discord und Spenden“ steht, ob StreamElements und Streamlabs verbunden sind, sonst den Token neu kopieren. Bei Ko-fi steht dort, was zuletzt ankam oder abgelehnt wurde. Kam nichts an, öffne die Webhook-Adresse im Browser: Sie sagt, ob sie stimmt. Siehe ${link('spenden', 'Spenden')}.</dd>
        <dt>Skriptfehler.</dt>
        <dd>Die Meldung steht im <i>Live-Log</i> mit Zeilennummer. Häufig: Tippfehler im Namen eines CPH-Befehls (Groß-/Kleinschreibung zählt).</dd>
        <dt>Nichts davon hilft.</dt>
        <dd>Dann <a href="#ueber">melde den Fehler</a>. Version und Art der Installation sind im Formular schon eingetragen.</dd>
      </dl>` },

    // Nachschlagen (erzeugt)
    { id: 'trigger', gruppe: 'Nachschlagen', titel: 'Trigger', text: () => triggerSeite() },
    { id: 'schritte', gruppe: 'Nachschlagen', titel: 'Schritte (Sub-Actions)', text: () => schritteSeite() },
    { id: 'funktionen', gruppe: 'Nachschlagen', titel: 'Funktionen', text: () => funktionenSeite() },
    { id: 'cph', gruppe: 'Nachschlagen', titel: 'CPH-Befehle', text: () => cphSeite() },
  ];

  // ---------- erzeugte Seiten ----------
  const EXTRA_ARGS = {
    'Command.Triggered': { command: '!so', commandName: 'Shoutout', rawInput: 'anna toll', input0: 'anna', input1: 'toll', inputCount: 2, user: 'Beispiel', userName: 'beispiel', message: '!so anna toll' },
    'Timer.Elapsed': { timerName: 'Werbung', timerId: '…', timerInterval: 900 },
    'Custom.CodeTrigger': { triggerName: 'meinTrigger', '…': 'alles, was mitgeschickt wurde' },
    'Obs.SceneChanged': { sceneName: 'Szene 2' },
    'StreamElements.Tip': { tipUsername: 'Anna', tipAmount: 5, tipCurrency: 'EUR', tipMessage: 'Weiter so!', user: 'Anna', amount: 5, formattedAmount: '5,00 €', message: 'Weiter so!', provider: 'StreamElements' },
    'Streamlabs.Donation': { donationFrom: 'Anna', donationAmount: 5, donationCurrency: 'EUR', donationFormattedAmount: '€5.00', donationMessage: 'Weiter so!', user: 'Anna', formattedAmount: '€5.00', provider: 'Streamlabs' },
    'Kofi.Donation': { from: 'Anna', amount: 3, currency: 'EUR', message: 'Für einen Kaffee', isPublic: true, user: 'Anna', formattedAmount: '3,00 €', provider: 'Ko-fi' },
    'PayPal.Donation': { from: 'Anna', donationAmount: 5, currency: 'EUR', message: 'Weiter so!', platform: 'twitch', user: 'Anna', amount: 5, formattedAmount: '5,00 €', provider: 'PayPal' },
    'Kofi.Subscription': { from: 'Anna', amount: 5, currency: 'EUR', tier: 'Unterstützer', user: 'Anna', formattedAmount: '5,00 €' },
    'Kofi.Resubscription': { from: 'Anna', amount: 5, currency: 'EUR', tier: 'Unterstützer', user: 'Anna', formattedAmount: '5,00 €' },
    'Kofi.ShopOrder': { from: 'Anna', amount: 20, currency: 'EUR', itemCount: 1, user: 'Anna', formattedAmount: '20,00 €' },
    'Kofi.Commission': { from: 'Anna', amount: 50, currency: 'EUR', user: 'Anna', formattedAmount: '50,00 €' },
    'Musik.TitelGestartet': { song: 'Toto – Africa', title: 'Africa', artist: 'Toto', album: 'Toto IV', requestedBy: 'Anna', duration: 295 },
    'Kanalwache.KanalLive': { user: 'Anna', userName: 'anna', platform: 'twitch', title: 'Wir bauen weiter', game: 'Minecraft', viewers: 42, url: 'https://www.twitch.tv/anna' },
    'Steam.GameStarted': { user: 'Anna', game: 'Portal 2', gameId: 620, gameImage: 'https://…/header.jpg' },
    'Steam.GameStopped': { user: 'Anna', game: 'Portal 2', gameId: 620, gameImage: 'https://…/header.jpg' },
    'Steam.Achievement': { user: 'Anna', achievement: 'Weckruf', achievementText: 'Überlebe die manuelle Übersteuerung', achievementImage: 'https://…/icon.jpg', achievementPercent: 89.1, achievementsUnlocked: 12, achievementsTotal: 51, game: 'Portal 2', gameId: 620, gameImage: 'https://…/header.jpg' },
    'YouTube.Message': { user: 'Anna', userName: 'anna@youtube', userId: 'UC…', message: 'Hallo', msgId: '…', role: 1, isModerator: false, isSubscribed: false, isBroadcaster: false },
    'YouTube.SuperChat': { user: 'Anna', userName: 'anna@youtube', amount: 5, currency: 'EUR', formattedAmount: '5,00 €', message: 'Weiter so!' },
    'YouTube.SuperSticker': { user: 'Anna', userName: 'anna@youtube', amount: 2, currency: 'EUR', formattedAmount: '2,00 €', message: 'Sticker-Text' },
    'YouTube.NewSponsor': { user: 'Anna', userName: 'anna@youtube', levelName: 'Mitglied', isUpgrade: false },
    'YouTube.MemberMileStone': { user: 'Anna', userName: 'anna@youtube', months: 6, levelName: 'Mitglied', message: 'Schon ein halbes Jahr' },
    'YouTube.MembershipGift': { user: 'Anna', userName: 'anna@youtube', gifts: 5, levelName: 'Mitglied' },
    'YouTube.BroadcastStarted': { broadcastId: '…', title: 'Mein Stream' },
    'Kick.ChatMessage': { user: 'Bob', userName: 'bob@kick', userId: '123', message: 'Hallo', msgId: '…', color: '#53FC18', role: 1, isModerator: false, isVip: false, isSubscribed: false, isBroadcaster: false },
    'Kick.Follow': { user: 'Bob', userName: 'bob@kick', userId: '123' },
    'Kick.Subscription': { user: 'Bob', userName: 'bob@kick', months: 1 },
    'Kick.Resubscription': { user: 'Bob', userName: 'bob@kick', cumulative: 3, months: 3 },
    'Kick.GiftSubscription': { user: 'Bob', userName: 'bob@kick', recipientUser: 'Anna', anonymous: false, fromSubBomb: false },
    'Kick.MassGiftSubscription': { user: 'Bob', userName: 'bob@kick', gifts: 5, anonymous: false },
    'Kick.KicksGifted': { user: 'Bob', userName: 'bob@kick', kicks: 500, giftName: 'Rage Quit', message: 'GG' },
    'Kick.RewardRedemption': { user: 'Bob', userName: 'bob@kick', rewardName: 'Trinken', rewardCost: 1000, rawInput: 'Prost', rewardId: '…' },
    'Kick.StreamOnline': { title: 'Mein Stream', startedAt: '…' },
    'Discord.Message': { message: 'Hallo zusammen', user: 'Anna', userName: 'anna', userId: '123456789012345678', channelName: 'allgemein', channelId: '…', messageId: '…', isBot: false },
    'Discord.MemberJoin': { user: 'Anna', userName: 'anna', userId: '123456789012345678', userAvatar: 'https://cdn.discordapp.com/…' },
    'Discord.MemberLeave': { user: 'Anna', userName: 'anna', userId: '123456789012345678' },
    'Discord.SlashCommand': { command: 'clip', input: '', user: 'Anna', userName: 'anna', userId: '123456789012345678', channelName: 'allgemein' },
  };
  function triggerSeite() {
    const AE = ActionEditor;
    const alle = Object.assign({}, eventArgs || {}, EXTRA_ARGS);
    if (!alle['Twitch.FirstWord'] && alle['Twitch.ChatMessage']) alle['Twitch.FirstWord'] = alle['Twitch.ChatMessage'];
    let h = `<p>Ein Trigger legt fest, <b>wann</b> eine Action läuft. Bei jedem steht, welche Argumente er mitbringt (mit Beispielwerten). Die nutzt du als ${c('%name%')}.</p>
      <p>Mit einer <b>Bedingung</b> (im Editor über Auswahllisten, gespeichert als Filter) läuft die Action nur, wenn ein Argument einen bestimmten Wert hat, z. B. ${c('rewardName = Hydrate')}. Beginnt der Wert mit ${c('re:')}, ist er ein regulärer Ausdruck, z. B. ${c('message = re:^!')} für alle Chatbefehle. Mit ${c('zahl:')} prüfst du einen Zahlenbereich, z. B. ${c('viewers = zahl:5-')} für Raids ab 5 Zuschauern oder ${c('bits = zahl:100-999')}. ${c('Twitch.*')} passt auf alle Twitch-Ereignisse.</p>`;
    if (!eventArgs) h += `<p class="hinweis">Argumente der Twitch-Ereignisse konnten nicht geladen werden.</p>`;
    h += '<div class="wiki-filter"><input id="wiki-trigger-suche" placeholder="Trigger oder Argument suchen …"></div>';
    for (const [bereich, liste] of AE.BEREICHE) {
      h += `<h3>${esc(bereich)}</h3>`;
      for (const [typ, name] of Object.entries(liste)) {
        const a = alle[typ];
        const argText = a ? Object.entries(a).filter(([, v]) => typeof v !== 'object' || v === null).map(([k, v]) => `<span class="wiki-arg">${c('%' + k + '%')} <small>${esc(String(v ?? '').slice(0, 40))}</small></span>`).join(' ') : '<small class="hinweis">siehe Live-Log beim ersten Auftreten</small>';
        h += `<div class="wiki-trigger" data-such="${esc((typ + ' ' + name + ' ' + (a ? Object.keys(a).join(' ') : '')).toLowerCase())}"><div><b>${esc(name)}</b> ${c(typ)}</div><div class="wiki-args">${argText}</div></div>`;
      }
    }
    return h;
  }

  function schritteSeite() {
    const AE = ActionEditor;
    const ERKL = {
      delay: 'Wartet die angegebene Zeit.', comment: 'Nur eine Notiz, tut nichts.', log: 'Schreibt einen Text ins Live-Log.',
      runAction: 'Startet eine andere Action mit denselben Argumenten.', random: 'Führt genau einen der eingeschalteten Schritte darin aus, zufällig gewählt. Gut für wechselnde Sprüche oder Sounds.', playSound: 'Spielt einen Sound über das ' + link('sounds', 'Sound-Overlay') + '.',
      broadcastJson: 'Schickt JSON an alle verbundenen Overlays (Ereignis General.Custom).', if: link('bedingungen', 'Bedingung') + ' mit Dann- und Sonst-Zweig.',
      while: link('bedingungen', 'Schleife') + ', solange der Vergleich stimmt.', loopBreak: 'Verlässt die aktuelle Schleife.', break: 'Beendet die ganze Action.',
      setArgument: 'Setzt ein Argument für die folgenden Schritte.', setGlobal: 'Speichert eine ' + link('variablen', 'globale Variable') + '.',
      getGlobal: 'Liest eine globale Variable in ein Argument.', randomNumber: 'Würfelt eine Zahl in ein Argument.',
      fetchUrl: 'Ruft eine Webadresse ab und legt die Antwort in ein Argument.', readFile: 'Liest eine Datei aus deinem Dateiordner (auf Wunsch eine zufällige Zeile).',
      writeFile: 'Schreibt oder hängt Text an eine Datei im Dateiordner.', script: 'JavaScript mit dem CPH-Objekt. ' + link('skripte', 'Skripte'),
      call: 'Ruft eine ' + link('funktionen', 'Funktion') + ' auf, z. B. Chatnachricht senden oder Szene wechseln.',
    };
    const gruppen = {};
    for (const [typ, t] of Object.entries(AE.TYPEN)) (gruppen[t.gruppe] = gruppen[t.gruppe] || []).push([typ, t]);
    let h = `<p>Schritte (bei Streamer.bot „Sub-Actions“) fügst du im Editor mit <i>+ Schritt</i> hinzu. In der JSON-Ansicht steht der Typ in ${c('type')}.</p>`;
    for (const [g, liste] of Object.entries(gruppen)) {
      h += `<h3>${esc(g)}</h3>` + tabelle(['Schritt', 'Was er tut', 'Felder'], liste.map(([typ, t]) => [
        `<b>${esc(t.titel)}</b><br>${c(typ)}`, ERKL[typ] || '',
        t.felder.map(f => `${c(f[0])} ${esc(f[1])}`).join('<br>') + (t.listen ? '<br>' + t.listen.map(l => `${c(l[0])} Schritte „${esc(l[1])}“`).join('<br>') : ''),
      ]));
    }
    return h;
  }

  function funktionenSeite() {
    const AE = ActionEditor;
    const gruppen = {};
    for (const o of status.ops || []) {
      if (o.nurOberflaeche) continue;
      const g = AE.OP_GRUPPEN[o.name.split('.')[0]] || o.name.split('.')[0];
      (gruppen[g] = gruppen[g] || []).push(o);
    }
    let h = `<p>Funktionen rufst du im Editor über <i>+ Schritt → Funktionen</i> auf (Schritt-Typ ${c('call')}) oder im Skript mit ${c('CPH.Call("name", {…})')}. Parameter mit <b>?</b> sind optional. Das Ergebnis kannst du mit <i>Ergebnis in</i> in ein Argument legen.</p>
      <div class="wiki-filter"><input id="wiki-op-suche" placeholder="Funktion suchen …"></div>
      <p class="hinweis">${Object.keys(gruppen).map(g => `<a href="#" data-sprung="${esc(g)}">${esc(g)}</a>`).join(' · ')}</p>`;
    for (const [g, liste] of Object.entries(gruppen)) {
      h += `<h3 data-anker="${esc(g)}">${esc(g)}</h3>` + liste.map(o => {
        const params = AE.opParams(o.name);
        const text = o.description.replace(/\s*\{[^{}]*\}\s*$/, '');
        return `<div class="wiki-op" data-such="${esc((o.name + ' ' + o.description).toLowerCase())}"><div>${c(o.name)} ${esc(text)}</div>${params.length ? `<div class="wiki-args">${params.map(p => `<span class="wiki-arg">${c(p.name + (p.optional ? '?' : ''))}${p.hinweis ? ` <small>${esc(p.hinweis)}</small>` : ''}</span>`).join(' ')}</div>` : ''}</div>`;
      }).join('');
    }
    return h;
  }

  const CPH = [
    ['Allgemein', [
      ['Call(funktion, parameter)', 'beliebige ' + link('funktionen', 'Funktion') + ' aufrufen'], ['LogInfo(text)', 'ins Live-Log (auch LogWarn, LogError, LogDebug)'],
      ['Wait(ms)', 'warten'], ['Between(min, max)', 'Zufallszahl'], ['SetArgument(name, wert)', 'Argument für spätere Schritte setzen'],
      ['TryGetArg(name)', 'Argument lesen (oder undefined)'], ['RunAction(name, warten = true)', 'andere Action starten'],
      ['TriggerCodeEvent(name, extra)', 'Trigger <i>Code-Trigger</i> auslösen'], ['FetchUrl(url)', 'Webadresse abrufen, liefert den Text'],
      ['GetGlobalVar(name, dauerhaft = true)', 'globale Variable lesen'], ['SetGlobalVar(name, wert, dauerhaft = true)', 'globale Variable setzen'], ['UnsetGlobalVar(name)', 'globale Variable löschen'],
      ['WebsocketBroadcastJson(json)', 'JSON an alle Overlays'], ['WebsocketBroadcastString(text)', 'Text an alle Overlays'],
    ]],
    ['Actions, Befehle, Timer, Warteschlangen', [
      ['EnableAction(name)', 'Action einschalten (DisableAction: ausschalten)'], ['ActionExists(name)', 'true/false'],
      ['EnableCommand(name)', 'Chatbefehl einschalten, Name oder !befehl (DisableCommand)'], ['EnableTimer(name)', 'Timer einschalten (DisableTimer)'],
      ['PauseActionQueue(name)', 'Warteschlange anhalten (PauseAllActionQueues: alle)'], ['ResumeActionQueue(name, leeren = false)', 'fortsetzen, optional vorher Wartende verwerfen (ResumeAllActionQueues)'],
      ['ClearActionQueue(name)', 'Wartende verwerfen, liefert die Anzahl'],
    ]],
    ['Twitch', [
      ['SendMessage(text, alsBot = true)', 'Chatnachricht'], ['TwitchAnnounce(text, farbe)', 'Ankündigung'], ['TwitchSendShoutoutByLogin(login)', 'Shoutout'],
      ['TwitchGetUserInfoByLogin(login)', 'Infos zu einem Nutzer (auch TwitchGetExtendedUserInfoByLogin)'], ['SetChannelTitle(titel)', 'Streamtitel ändern'], ['SetChannelGame(spiel)', 'Kategorie ändern'],
      ['TwitchPollCreate(titel, antworten, sekunden, punkteProStimme)', 'Umfrage starten'], ['TwitchPollTerminate()', 'Umfrage beenden (TwitchPollArchive: und ausblenden)'],
      ['TwitchPredictionCreate(titel, ausgänge, sekunden)', 'Vorhersage starten'], ['TwitchPredictionLock()', 'Vorhersage sperren'], ['TwitchPredictionResolve(id, gewinner)', 'auflösen'], ['TwitchPredictionCancel()', 'abbrechen'],
      ['TwitchTimeoutUser(nutzer, sekunden, grund)', 'Timeout'], ['TwitchBanUser(nutzer, grund)', 'Bann'], ['TwitchUnbanUser(nutzer)', 'Bann aufheben'],
      ['TwitchDeleteChatMessage(msgId)', 'Nachricht löschen'], ['TwitchClearChatMessages()', 'Chat leeren'],
      ['TwitchEmoteOnly(an)', 'Nur-Emote-Modus (auch TwitchSubscriberOnly, TwitchSlowMode(sek), TwitchFollowerMode(min))'],
      ['TwitchAddVip(nutzer)', 'VIP geben (TwitchRemoveVip, TwitchAddModerator, TwitchRemoveModerator)'],
      ['TwitchRunCommercial(sekunden)', 'Werbung starten'], ['TwitchStartRaid(kanal)', 'Raid starten (TwitchCancelRaid)'], ['CreateClip()', 'Clip erstellen'], ['CreateStreamMarker(text)', 'Marker setzen'],
      ['TwitchGetRewards()', 'alle Kanalpunkte-Belohnungen'], ['CreateReward(name, kosten, beschreibung)', 'Belohnung anlegen'], ['DeleteReward(belohnung)', 'Belohnung löschen'],
      ['EnableReward(belohnung)', 'einschalten (DisableReward, PauseReward, UnPauseReward); belohnung = Name oder ID'],
      ['UpdateRewardCost(belohnung, kosten, dazu = false)', 'Kosten ändern, mit dazu = true addieren'], ['UpdateRewardTitle(belohnung, name)', 'umbenennen (UpdateRewardPrompt: Beschreibung)'],
      ['TwitchRedemptionFulfill()', 'aktuelle Einlösung erledigt (TwitchRedemptionCancel: Punkte zurück)'],
    ]],
    ['Punkte, Zitate, Gruppen, Discord', [
      ['GetPoints(nutzer)', 'Punkte abfragen'], ['AddPoints(nutzer, menge)', 'Punkte geben, liefert neuen Stand'], ['RemovePoints(nutzer, menge)', 'Punkte abziehen'],
      ['SetPoints(nutzer, menge)', 'Punkte festsetzen'], ['SpendPoints(nutzer, menge)', 'nur abziehen, wenn genug da ist; liefert ok und points'], ['GetTopPoints(anzahl)', 'Bestenliste'],
      ['AddQuote(text, autor)', 'Zitat speichern'], ['GetQuote(nr)', 'Zitat holen'], ['GetRandomQuote()', 'zufälliges Zitat'], ['DeleteQuote(nr)', 'Zitat löschen'],
      ['AddUserToGroup(nutzer, gruppe)', 'in Gruppe aufnehmen'], ['RemoveUserFromGroup(nutzer, gruppe)', 'aus Gruppe entfernen'], ['UserInGroup(nutzer, gruppe)', 'true/false'],
      ['UsersInGroup(gruppe)', 'Mitglieder'], ['GetGroups()', 'alle Gruppen'], ['ClearUsersFromGroup(gruppe)', 'Gruppe leeren'],
      ['DiscordPostTextToWebhook(webhook, text)', 'Discord-Nachricht (Webhook-Name oder URL)'], ['DiscordBotSend(kanal, text)', 'Discord-Nachricht als Bot'], ['DiscordAddRole(nutzer, rolle)', 'Discord-Rolle vergeben'], ['DiscordSend({webhook, content, title, …})', 'Discord-Nachricht mit Karte'],
    ]],
    ['Sound und OBS', [
      ['PlaySound(datei, lautstärke, warten)', 'Sound abspielen'], ['StopAllSounds()', 'alle Sounds stoppen'],
      ['ObsSetScene(szene)', 'Szene wechseln'], ['ObsGetCurrentScene()', 'aktuelle Szene'], ['ObsShowSource(szene, quelle)', 'Quelle einblenden (ObsHideSource, ObsSetSourceVisibility)'],
      ['ObsSetFilterState(quelle, filter, an)', 'Filter schalten'], ['ObsSendRaw(anfrage, daten)', 'beliebige OBS-WebSocket-Anfrage'],
    ]],
    ['Dateien (im eigenen Dateiordner)', [
      ['ReadFile(pfad)', 'Text lesen'], ['WriteFile(pfad, text, anhängen)', 'Text schreiben'], ['ListFiles(ordner, endungen)', 'Dateien auflisten'],
      ['ListDirectories(ordner)', 'Ordner auflisten'], ['FileExists(pfad)', 'gibt es die Datei?'], ['DirectoryExists(pfad)', 'gibt es den Ordner?'],
      ['MoveFile(von, nach)', 'verschieben'], ['DeleteFile(pfad)', 'löschen'],
    ]],
  ];
  function cphSeite() {
    return `<p>Diese Befehle gibt es in ${link('skripte', 'Skripten')} auf dem Objekt ${c('CPH')}. Die Namen entsprechen Streamer.bot, wo es sinnvoll ist.</p>` +
      CPH.map(([g, l]) => `<h3>${esc(g)}</h3>` + tabelle(['Befehl', 'Was er tut'], l.map(([s, d]) => [c('CPH.' + s), d]))).join('');
  }

  // ---------- Anzeige ----------
  let aktuell = 'start';
  const textVon = s => typeof s.text === 'function' ? s.text() : s.text;
  const nurText = html => html.replace(/<[^>]+>/g, ' ').replace(/&[a-z#0-9]+;/g, ' ').replace(/\s+/g, ' ');

  function leiste(treffer) {
    let h = '', g = null;
    for (const s of SEITEN) {
      if (treffer && !treffer.has(s.id)) continue;
      if (s.gruppe !== g) { g = s.gruppe; h += `<li class="gruppe">${esc(g)}</li>`; }
      h += `<li class="${s.id === aktuell ? 'aktiv' : ''}"><a href="#hilfe/${s.id}">${esc(s.titel)}</a></li>`;
    }
    $('#wiki-nav').innerHTML = h || '<li class="hinweis">Nichts gefunden</li>';
  }

  function zeigeSeite(id) {
    const s = SEITEN.find(x => x.id === id) || SEITEN[0];
    aktuell = s.id;
    const idx = SEITEN.indexOf(s), vor = SEITEN[idx - 1], nach = SEITEN[idx + 1];
    $('#wiki-seite').innerHTML = `<div class="wiki-pfad">${esc(s.gruppe)}</div><h2>${esc(s.titel)}</h2>${textVon(s)}
      <div class="wiki-weiter">${vor ? `<a href="#hilfe/${vor.id}">← ${esc(vor.titel)}</a>` : '<span></span>'}${nach ? `<a href="#hilfe/${nach.id}">${esc(nach.titel)} →</a>` : ''}</div>`;
    $('#wiki-seite').scrollTop = 0;
    window.scrollTo(0, 0);
    leiste($('#wiki-suche').value.trim() ? suche($('#wiki-suche').value) : null);
    // Filter auf Nachschlage-Seiten
    const filter = (inp, sel) => { if (inp) inp.oninput = () => { const q = inp.value.toLowerCase().trim(); document.querySelectorAll(sel).forEach(el => el.hidden = q && !el.dataset.such.includes(q)); }; };
    filter($('#wiki-trigger-suche'), '.wiki-trigger');
    filter($('#wiki-op-suche'), '.wiki-op');
    document.querySelectorAll('[data-wiki-kopie]').forEach(b => b.onclick = async () => {
      const prompt = b.dataset.wikiKopie === 'prompt';
      await kopieren(prompt ? FROSCH_PROMPT() + '\n\n' + vorlage : vorlage);
      toast(prompt ? 'Prompt mit Vorlage kopiert, jetzt bei der KI einfügen' : 'Code kopiert');
    });
    document.querySelectorAll('[data-sprung]').forEach(a => a.onclick = e => { e.preventDefault(); document.querySelector(`[data-anker="${CSS.escape(a.dataset.sprung)}"]`)?.scrollIntoView({ behavior: 'smooth' }); });
  }

  // Volltextsuche über alle Seiten; Ergebnisliste mit Textausschnitt
  function suche(q) {
    const w = q.toLowerCase().split(/\s+/).filter(Boolean);
    const treffer = new Set();
    for (const s of SEITEN) {
      const t = (s.titel + ' ' + nurText(textVon(s))).toLowerCase();
      if (w.every(x => t.includes(x))) treffer.add(s.id);
    }
    return treffer;
  }
  function suchErgebnis(q) {
    const w = q.toLowerCase().split(/\s+/).filter(Boolean);
    const ids = suche(q);
    leiste(ids);
    const h = SEITEN.filter(s => ids.has(s.id)).map(s => {
      const t = nurText(textVon(s));
      const i = t.toLowerCase().indexOf(w[0]);
      const aus = esc(t.slice(Math.max(0, i - 60), i + 120)).replace(new RegExp('(' + w.map(x => x.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|') + ')', 'gi'), '<mark>$1</mark>');
      return `<div class="wiki-treffer"><a href="#hilfe/${s.id}"><b>${esc(s.titel)}</b></a> <small class="hinweis">${esc(s.gruppe)}</small><p>…${aus}…</p></div>`;
    }).join('');
    $('#wiki-seite').innerHTML = `<h2>Suche: „${esc(q)}“</h2>` + (h || '<p class="hinweis">Keine Treffer. Andere Wörter versuchen, z. B. „Sound“, „Punkte“, „Filter“.</p>');
  }

  async function laden() {
    if (!eventArgs) { try { eventArgs = await op('twitch.eventArgs'); } catch { eventArgs = null; } }
    if (!vorlage) { try { const r = await fetch('vorlage-overlay.html'); if (r.ok) vorlage = await r.text(); } catch {} }
    const id = (location.hash.match(/^#hilfe\/([\w-]+)/) || [])[1] || aktuell;
    zeigeSeite(id);
  }

  let suchTimer;
  $('#wiki-suche').oninput = () => {
    clearTimeout(suchTimer);
    suchTimer = setTimeout(() => {
      const q = $('#wiki-suche').value.trim();
      if (q) suchErgebnis(q); else zeigeSeite(aktuell);
    }, 200);
  };
  window.addEventListener('hashchange', () => {
    const m = location.hash.match(/^#hilfe\/([\w-]+)/);
    if (!m) return;
    if (!$('#hilfe').classList.contains('aktiv')) { document.querySelector('#tabs button[data-tab="hilfe"]').click(); return; }
    $('#wiki-suche').value = '';
    zeigeSeite(m[1]);
  });

  return { laden, SEITEN };
})();
