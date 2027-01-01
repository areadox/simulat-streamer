# Schreibt den Text der Release-Seite und gibt den Titel zurück: mit -Vorab für „vorabversion“, sonst
# für die stabile Version („windows-programm“).
# Die Seiten bleiben immer dieselben; GitHub zeigt dort nur das Datum der ersten Veröffentlichung,
# deshalb stehen Version, Datum und Neuerungen im Titel und im Text.
param([Parameter(Mandatory)][string]$Stand, [Parameter(Mandatory)][string]$Ziel, [switch]$Vorab)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8

function Berlin($iso) {
  [TimeZoneInfo]::ConvertTimeBySystemTimeZoneId([DateTimeOffset]::Parse($iso, [cultureinfo]::InvariantCulture), 'W. Europe Standard Time')
}

# -DateKind gibt es erst in neueren PowerShells: den Zeitpunkt lieber direkt aus Git holen
$s = Get-Content $Stand -Raw | ConvertFrom-Json
$zeit = Berlin (git log -1 --format=%cI $s.commit)
$version, $vorabNummer = "$(git show "$($s.commit):streambot-server/VERSION")".Trim() -split '-'
if ($LASTEXITCODE) { throw 'VERSION nicht gefunden' }
$url = 'https://github.com/areadox/simulat-streamer'
$dl = "$url/releases/download/$(if ($Vorab) { 'vorabversion' } else { 'windows-programm' })"
if ($Vorab) {
  $version += " Vorabversion $vorabNummer"
  $hinweis = "**Das ist eine Vorabversion**: zum Ausprobieren, bevor daraus eine stabile Version wird. Die stabile Version steht [hier]($url/releases/tag/windows-programm).`n`n*This is a pre-release. The stable version is [here]($url/releases/tag/windows-programm).*`n`n"
}

$t = @"
${hinweis}Version $version vom $($zeit.ToString('dd.MM.yyyy, HH:mm')) Uhr

| Herunterladen | Beim ersten Start |
|---|---|
| **[Windows 10 und 11]($dl/simulat-streamer-setup.exe)** | Installer ausführen. Windows warnt, weil er nicht signiert ist: *Weitere Informationen → Trotzdem ausführen*. |
| **[Mac ab macOS 12]($dl/simulat-streamer-mac.dmg)** | Programm in den Ordner *Programme* ziehen und dort starten. macOS blockiert es zuerst: *Fertig*, dann *Systemeinstellungen → Datenschutz & Sicherheit → Dennoch öffnen*. |
| **[Linux (x86, 64 Bit)]($dl/simulat-streamer-linux.AppImage)** | In den Eigenschaften der Datei *Ausführen erlauben* anhaken und starten. |

Ist das Programm schon installiert, reicht der Knopf *Jetzt updaten* unter *Benutzer & Update*$(if ($Vorab) { ', wenn dort *Alle, auch Vorabversionen* gewählt ist. Die Ausgaben für Mac und Linux können ein paar Minuten nach der für Windows erscheinen' }). [Anleitung]($url/tree/main/streambot-server/crates/programm)

*English: pick the download for your system above. On a Mac, drag the program into Applications, open it, click Done, then System Settings → Privacy & Security → Open Anyway. On Linux, allow executing the file. The interface is available in German and English. Changes are listed in German.*

## Neuerungen

"@

# nur was im Programm landet, die letzten 40 Änderungen seit der ersten Ausgabe
$tag = ''
git log --no-merges -40 --format='%cI|%s' "3b6d35e..$($s.commit)" -- ':/streambot-server' ':(top,glob)*-overlay/**' ':(top,exclude,glob)**/*.md' | ForEach-Object {
  $wann, $text = $_ -split '\|', 2
  $d = (Berlin $wann).ToString('dd.MM.yyyy')
  if ($d -ne $tag) { $t += "`n**$d**`n"; $tag = $d }
  # sonst würde GitHub aus @name eine Erwähnung und aus <…> HTML machen
  $t += '- ' + $text.Replace('&', '&amp;').Replace('<', '&lt;').Replace('@', '&#64;') + "`n"
}
if ($LASTEXITCODE) { throw 'git log fehlgeschlagen' }
if (-not $tag) { throw 'Keine Neuerungen gefunden' }

$t += "`n---`n[Quellcode dieser Version]($url/tree/$($s.commit)) · SHA-256 des Windows-Installers: ``$($s.sha256)```n"
Set-Content $Ziel $t -Encoding utf8NoBOM
"Simulat-Streamer $version ($($zeit.ToString('dd.MM.yyyy')))"
