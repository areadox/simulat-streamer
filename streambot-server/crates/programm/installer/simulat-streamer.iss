; Windows-Installer für den Simulat-Streamer (Inno Setup 6).
; Wird von .github/workflows/windows-programm.yaml gebaut:
;   ISCC /DVersion=0.1.123 /DQuelle=<Ordner mit simulat-streamer.exe, ffmpeg.exe und overlays> simulat-streamer.iss
;
; Installiert ohne Adminrechte nur für den angemeldeten Benutzer, damit auch Updates ohne Nachfrage
; durchlaufen. Die Daten liegen getrennt davon in %LOCALAPPDATA%\Simulat-Streamer.

#ifndef Version
  #define Version "0.1.0"
#endif
#ifndef Quelle
  #define Quelle "paket"
#endif

[Setup]
AppId={{B0B5A2B7-6A0E-4C57-9E53-2D7E0B7B6C1F}
AppName=Simulat-Streamer
AppVersion={#Version}
AppPublisher=areadox
AppPublisherURL=https://github.com/areadox/simulat-streamer
AppSupportURL=https://github.com/areadox/simulat-streamer/issues
AppCopyright=Copyright (C) 2026 areadox
DefaultDirName={localappdata}\Programs\Simulat-Streamer
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=.
OutputBaseFilename=simulat-streamer-setup
SetupIconFile=..\simulat-streamer.ico
UninstallDisplayIcon={app}\simulat-streamer.exe
UninstallDisplayName=Simulat-Streamer
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; das Programm beendet sich selbst, siehe PrepareToInstall
CloseApplications=no

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
de.Autostart=Mit Windows starten
en.Autostart=Start with Windows
de.DesktopSymbol=Symbol auf dem Desktop
en.DesktopSymbol=Desktop icon
de.Starten=Simulat-Streamer jetzt starten
en.Starten=Start Simulat-Streamer now
de.Schluessel=Schlüssel wiederherstellen
en.Schluessel=Restore key
de.LaeuftNoch=Der Simulat-Streamer läuft noch und lässt sich nicht beenden. Bitte im Symbol neben der Uhr „Beenden“ wählen und es noch einmal versuchen.
en.LaeuftNoch=Simulat-Streamer is still running. Please quit it from its icon next to the clock and try again.
de.DatenLoeschen=Auch deine Daten löschen (Actions, Zugänge, Overlays, Sounds und Sicherungen)?%n%nMit „Nein“ bleiben sie erhalten und sind nach einer neuen Installation wieder da.
en.DatenLoeschen=Also delete your data (actions, accounts, overlays, sounds and backups)?%n%nChoose "No" to keep it for a later installation.

[Tasks]
Name: "autostart"; Description: "{cm:Autostart}"
Name: "desktop"; Description: "{cm:DesktopSymbol}"; Flags: unchecked

[InstallDelete]
; mitgelieferte Overlays, die es in der neuen Version nicht mehr gibt
Type: filesandordirs; Name: "{app}\overlays"

[Files]
Source: "{#Quelle}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Simulat-Streamer\Simulat-Streamer"; Filename: "{app}\simulat-streamer.exe"
Name: "{autoprograms}\Simulat-Streamer\{cm:Schluessel}"; Filename: "{app}\simulat-streamer.exe"; Parameters: "--schluessel-wiederherstellen"
Name: "{autodesktop}\Simulat-Streamer"; Filename: "{app}\simulat-streamer.exe"; Tasks: desktop

[Registry]
; den Eintrag schreibt das Programm selbst (Schalter im Menü), hier nur das Aufräumen
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Simulat-Streamer"; Flags: dontcreatekey uninsdeletevalue

[Run]
; nicht bei Updates, sonst ginge ein später ausgeschalteter Autostart wieder an
Filename: "{app}\simulat-streamer.exe"; Parameters: "--autostart-an"; Tasks: autostart; Check: not WizardSilent
Filename: "{app}\simulat-streamer.exe"; Description: "{cm:Starten}"; Flags: nowait postinstall skipifsilent

[Code]
function Beenden(): Boolean;
var
  Code: Integer;
  Exe: String;
begin
  Exe := ExpandConstant('{app}\simulat-streamer.exe');
  Result := True;
  if FileExists(Exe) then
    Result := Exec(Exe, '--beenden', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not Beenden() then
    Result := CustomMessage('LaeuftNoch');
end;

// Nach einem Update aus der Weboberfläche (still) das Programm wieder starten, auch wenn die
// Installation nicht geklappt hat; dann läuft der bisherige Stand weiter.
procedure DeinitializeSetup();
var
  Code: Integer;
  Exe: String;
begin
  if not WizardSilent then
    Exit;
  try
    Exe := ExpandConstant('{app}\simulat-streamer.exe');
    if FileExists(Exe) then
      Exec(Exe, '--leise --warten', '', SW_SHOWNORMAL, ewNoWait, Code);
  except
  end;
end;

function InitializeUninstall(): Boolean;
begin
  Result := Beenden();
  if not Result then
    SuppressibleMsgBox(CustomMessage('LaeuftNoch'), mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    if SuppressibleMsgBox(CustomMessage('DatenLoeschen'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(ExpandConstant('{localappdata}\Simulat-Streamer'), True, True, True);
end;
