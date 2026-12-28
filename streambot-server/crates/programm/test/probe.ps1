# Probiert das Windows-Programm von der Installation bis zur Deinstallation aus.
# Nur für den Workflow gedacht: überschreibt eine vorhandene Installation samt Daten!
param([Parameter(Mandatory)][string]$Alt, [Parameter(Mandatory)][string]$Neu)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
if (-not $env:CI) { throw 'Nur im Workflow ausführen' }

$app = "$env:LOCALAPPDATA\Programs\Simulat-Streamer"
$exe = "$app\simulat-streamer.exe"
$daten = "$env:LOCALAPPDATA\Simulat-Streamer"
$url = 'http://127.0.0.1:8091'
$overlays = 'http://127.0.0.1:8080'
$aus = New-Item -ItemType Directory -Force probe
$Neu = (Resolve-Path $Neu).Path

function Pruefe($was, $ok) {
  if (-not $ok) { throw "FEHLER: $was" }
  Write-Host "ok  $was"
}
function Warte($was, [scriptblock]$bis, $sek = 60) {
  $ende = (Get-Date).AddSeconds($sek)
  while ((Get-Date) -lt $ende) {
    try { if (& $bis) { Write-Host "ok  $was"; return } } catch { }
    Start-Sleep -Milliseconds 500
  }
  throw "FEHLER: $was (nach $sek s)"
}
function Api($pfad, $methode = 'GET', $daten) {
  $a = @{ Uri = "$url/api/$pfad"; Method = $methode; TimeoutSec = 15 }
  if ($null -ne $daten) { $a.Body = ConvertTo-Json $daten -Depth 9 -Compress; $a.ContentType = 'application/json; charset=utf-8' }
  Invoke-RestMethod @a
}
function Code($kopf, $adresse = "$url/") { curl.exe -s -o NUL -w '%{http_code}' -H $kopf $adresse }
function Bild($name) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $g = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $b = New-Object System.Drawing.Bitmap $g.Width, $g.Height
  [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($g.Location, [System.Drawing.Point]::Empty, $g.Size)
  $b.Save("$aus\$name.png")
}

try {
  # ---------- Installieren ----------
  # ohne -Wait: das würde auch auf das Programm warten, das der Installer startet
  $p = Start-Process $Alt '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru
  $null = $p.Handle
  Pruefe 'Installer läuft durch' ($p.WaitForExit(180000) -and $p.ExitCode -eq 0)
  Warte 'Weboberfläche antwortet ohne Anmeldung' { (Api me).openMode }
  $ich = Api me
  Pruefe 'WebSocket-Passwort ist gesetzt' ($ich.wsPassword.Length -eq 32)
  $offen = Get-NetTCPConnection -State Listen -OwningProcess (Get-Process simulat-streamer).Id
  Pruefe 'vier Ports, nur auf diesem PC' ($offen.Count -eq 4 -and -not ($offen | Where-Object LocalAddress -ne '127.0.0.1'))
  Pruefe 'fremder Name wird abgelehnt' ((Code 'Host: boese.example') -eq '403')
  Pruefe 'Programm steht als solches in der API' ((Api internet).programm)
  Pruefe 'Laufwerk mitten im Pfad wird abgelehnt' ((Code 'X: 1' "$overlays/o/$($ich.overlayPath.Split('/')[2])/a/C:x") -eq '400')

  # ---------- eingebaute Twitch-Anwendung ----------
  Pruefe 'Twitch-Client-ID ist eingebaut' (Api status).modules.twitch.configured
  # Nur anzeigen: Ist Twitch gerade nicht erreichbar, soll das den Bau nicht aufhalten.
  $id = $env:SIMULAT_TWITCH_CLIENT_ID
  $code = curl.exe -s -o NUL -w '%{http_code}' https://id.twitch.tv/oauth2/device -d "client_id=$id" -d 'scopes=user:read:chat'
  Write-Host "Twitch: Anmeldecode anfordern -> $code (200 = Client-ID gültig)"
  # mit falschem Token: „Invalid refresh token“ heißt öffentlich, eine Klage übers Secret heißt vertraulich
  $antwort = curl.exe -s https://id.twitch.tv/oauth2/token -d "client_id=$id" -d 'grant_type=refresh_token' -d 'refresh_token=falsch'
  Write-Host "Twitch: Erneuern ohne Secret -> $antwort"

  # zweiter Start: beendet sich gleich wieder
  $p = Start-Process $exe '--leise' -PassThru
  Pruefe 'läuft nur einmal' ($p.WaitForExit(10000) -and @(Get-Process simulat-streamer).Count -eq 1)

  Start-Process $exe '--autostart-an' -Wait
  $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
  Pruefe 'Autostart eingetragen' ((Get-ItemProperty $run).'Simulat-Streamer' -eq "`"$exe`" --leise")

  # ---------- Overlays ----------
  Api 'overlays/alert-overlay/install' POST @{} | Out-Null
  Pruefe 'Overlay wird ausgeliefert' ((curl.exe -sL "$overlays$($ich.overlayPath)alert-overlay/follow-alert.html") -join "`n" | Select-String 'STREAMBOT_SERVER' -Quiet)
  Pruefe 'alte Overlay-Adresse führt zur neuen' ((curl.exe -s "$url$($ich.overlayPath)alert-overlay/follow-alert.html") -join "`n" | Select-String "':8080'" -SimpleMatch -Quiet)

  # ---------- Multistream mit dem mitgelieferten FFmpeg ----------
  Pruefe 'FFmpeg gefunden' (Api 'ops/multistream.status' POST @{}).ffmpeg
  $empfang = Start-Process "$app\ffmpeg.exe" '-loglevel', 'error', '-y', '-listen', '1', '-i', 'rtmp://127.0.0.1:1936/live/test', '-t', '5', '-c', 'copy', "$aus\empfangen.flv" -PassThru -WindowStyle Hidden
  $c = Api 'ops/multistream.config' POST @{}
  $c.an = $true; $c.obsHost = '127.0.0.1'
  $c.ziele = @(@{ id = 'a'; name = 'Test'; plattform = 'eigen'; url = 'rtmp://127.0.0.1:1936/live'; key = 'test'; tonspur = 1; an = $true })
  Api 'ops/multistream.setConfig' POST $c | Out-Null
  Start-Sleep 3
  $udp = Get-NetUDPEndpoint -LocalPort $c.port
  Pruefe 'SRT-Eingang nur auf diesem PC' (@($udp).Count -ge 1 -and -not ($udp | Where-Object LocalAddress -ne '127.0.0.1'))
  $sender = Start-Process "$app\ffmpeg.exe" "-loglevel error -re -f lavfi -i testsrc2=s=640x360:r=30 -f lavfi -i sine -map 0 -map 1 -c:v libx264 -preset ultrafast -g 30 -c:a aac -t 40 -f mpegts srt://127.0.0.1:$($c.port)?mode=caller" -PassThru -WindowStyle Hidden
  Warte 'Multistream kommt am Ziel an' { $empfang.HasExited -and (Get-Item "$aus\empfangen.flv").Length -gt 50000 } 45
  if (-not $sender.HasExited) { $sender.Kill() }

  # ---------- Client-ID eintragen, startet neu ----------
  $alt = (Get-Process simulat-streamer).Id
  Api programm POST @{ twitchClientId = 'abcdefghij0123456789abcdefghij' } | Out-Null
  Warte 'Neustart nach dem Eintragen der Client-ID' { (Get-Process simulat-streamer).Id -ne $alt -and (Api status).modules.twitch.configured }
  Warte 'altes FFmpeg ist weg, neues wartet auf OBS' { @(Get-Process ffmpeg).Count -eq 1 }

  # ---------- Update ----------
  Start-Process $exe '--beenden' -Wait
  Pruefe 'beendet sich auf Wunsch, FFmpeg auch' (-not (Get-Process simulat-streamer, ffmpeg -ErrorAction SilentlyContinue))
  Add-Content "$daten\einstellungen.env" "STREAMBOT_UPDATE_URL=http://127.0.0.1:8099`r`nSTREAMBOT_GITHUB_API=http://127.0.0.1:8099"
  $web = Start-Process python '-m', 'http.server', '8099', '--bind', '127.0.0.1', '--directory', "`"$Neu`"" -PassThru -WindowStyle Hidden
  Start-Sleep 2
  Start-Process $exe '--leise'
  Warte 'Update wird angeboten' { (Api update).stand.neu.Count -eq 1 }
  Api update POST @{ aktion = 'starten' } | Out-Null
  Warte 'ohne Echtheitsnachweis wird nichts installiert' { $u = (Api update).stand.update; $u.zustand -eq 'fehler' -and $u.meldung -match 'Echtheitsnachweis|proof of authenticity' }
  Pruefe 'und auch nichts geladen' (-not (Test-Path "$daten\data\update\simulat-streamer-setup.exe"))
  Start-Process $exe '--beenden' -Wait
  Add-Content "$daten\einstellungen.env" 'STREAMBOT_UPDATE_UNGEPRUEFT=1'
  Start-Process $exe '--leise'
  Warte 'Update wird wieder angeboten' { (Api update).stand.neu.Count -eq 1 }
  Api update POST @{ aktion = 'starten' } | Out-Null
  $soll = Get-Content "$Neu\stand.json" -Raw | ConvertFrom-Json
  Warte 'Update installiert sich und startet neu' { $u = Api update; $u.stand.update.zustand -eq 'fertig' -and $u.stand.aktuell -eq $soll.commit } 180
  Pruefe 'Daten sind noch da' ((Api me).wsPassword -eq $ich.wsPassword -and (Api status).modules.twitch.configured)
  Pruefe 'Update lässt den Autostart in Ruhe' ((Get-ItemProperty $run).'Simulat-Streamer')

  # ---------- Tray-Menü ----------
  Add-Type -Namespace W -Name U -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string k, string t);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
'@
  $f = [W.U]::FindWindowW('SimulatStreamer', [NullString]::Value)
  Pruefe 'Fenster für das Symbol da' ($f -ne [IntPtr]::Zero)
  [W.U]::PostMessageW($f, 0x8001, [IntPtr]::Zero, [IntPtr]0x0205) | Out-Null
  Start-Sleep 2
  Pruefe 'Menü ist offen' ([W.U]::FindWindowW('#32768', [NullString]::Value) -ne [IntPtr]::Zero)
  Bild menue
  Pruefe 'läuft bei offenem Menü weiter' ((Api me).openMode)

  # hart beendet: FFmpeg darf nicht übrig bleiben
  Stop-Process -Name simulat-streamer -Force
  Warte 'FFmpeg endet mit dem Programm' { -not (Get-Process ffmpeg -ErrorAction SilentlyContinue) } 10

  # ---------- Port belegt ----------
  $l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 8080); $l.Start()
  $p = Start-Process $exe '--leise' -PassThru
  Warte 'belegter Port wird gemeldet' { $p.Refresh(); $p.MainWindowHandle -ne 0 } 30
  Bild port-belegt
  $p.Kill(); $l.Stop()

  # ---------- Deinstallieren ----------
  Start-Process $exe '--leise'
  Warte 'startet wieder' { (Api me).openMode }
  $p = Start-Process "$app\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES' -Wait -PassThru
  Warte 'deinstalliert, Autostart weg' { -not (Test-Path $exe) -and -not (Get-ItemProperty $run).'Simulat-Streamer' }
  Pruefe 'Daten bleiben ohne Nachfrage erhalten' (Test-Path "$daten\data\users.db")
} catch {
  Bild fehler
  throw
} finally {
  Copy-Item "$daten\protokoll\*.log" $aus -ErrorAction SilentlyContinue
  Get-Content "$daten\protokoll\simulat-streamer.log" -Tail 60 -ErrorAction SilentlyContinue
  if ($web) { $web.Kill() }
}
# curl.exe hinterlässt sonst seinen letzten Rückgabewert
exit 0
